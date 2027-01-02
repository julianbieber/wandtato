//! A maze of rooms: which places in it are open, and how far each is from the nearest
//! wall.

mod plan;

use bevy::prelude::*;

pub use plan::{Dice, Part};
use plan::{Plan, PlannedRoom};

const SPACING: f32 = 12.0;
const SLACK: f32 = 0.05;
const ROOM_TO_SPARE: f32 = 2.0;
const ROUNDS_OUT_OF_THE_ROCK: usize = 24;
const AROUND_THE_DEEPEST: f32 = 48.0;

/// The radius of the largest body that gets through every opening.
pub const WIDEST_BODY: f32 = 24.0;

/// The rooms of a level and the rock between them, all of it connected for a body of
/// up to [`WIDEST_BODY`]. The middle is always open.
pub struct Maze {
    clearances: Vec<f32>,
    across: usize,
    down: usize,
    corner: Vec2,
    rooms: Vec<Room>,
    plan: Option<Plan>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Room {
    /// The place furthest from its openings that has some room around it. Any such place
    /// in a room without openings.
    pub deepest: Vec2,
    /// Whether it has a single opening.
    pub is_dead_end: bool,
    /// Whether the middle of the maze is in it.
    pub is_start: bool,
}

impl Maze {
    /// The maze of `rooms` rooms that belongs to `seed`, on ground of `size` around the
    /// origin. Beyond that ground there is rock to a depth of at least `margin`. For 6
    /// to 24 rooms.
    pub fn new(seed: u64, size: Vec2, margin: f32, rooms: usize) -> Self {
        (0..)
            .map(|attempt: u64| seed ^ attempt << 32)
            .find_map(|seed| Self::with_every_room(Plan::new(seed, size, rooms), size, margin))
            .expect("some layout has all of its rooms connected")
    }

    /// One empty room without openings around the origin. It covers `room`, the walls
    /// around it included, and the rest of the ground is rock. `size` and `margin` are
    /// those of [`Maze::new`].
    pub fn single_room(seed: u64, size: Vec2, margin: f32, room: Vec2) -> Self {
        Self::with_every_room(Plan::single_room(seed, room), size, margin)
            .expect("a single room is connected")
    }

    fn with_every_room(plan: Plan, size: Vec2, margin: f32) -> Option<Self> {
        let mut maze = Self::solid(size, margin);
        maze.dig(&plan);
        maze.measure();
        if maze.fill_pockets() {
            maze.measure();
        }
        let rooms = plan.rooms().iter();
        maze.rooms = rooms
            .map(|room| maze.survey(room))
            .collect::<Option<Vec<Room>>>()?;
        maze.plan = Some(plan);
        Some(maze)
    }

    /// The rooms of a maze made by [`Maze::new`] or [`Maze::single_room`].
    pub fn rooms(&self) -> &[Room] {
        &self.rooms
    }

    /// The rooms that each opening joins, by their index in [`Maze::rooms`]. No two
    /// openings join the same two.
    pub fn openings(&self) -> impl Iterator<Item = [usize; 2]> {
        self.plan.iter().flat_map(Plan::joined_rooms)
    }

    /// Which of [`Maze::rooms`] or [`Maze::openings`] an open place belongs to. Of a
    /// place inside the rock it names whichever part is there. `None` beyond the rooms.
    pub fn part_at(&self, at: Vec2) -> Option<Part> {
        self.plan.as_ref()?.part_at(at)
    }

    fn survey(&self, room: &PlannedRoom) -> Option<Room> {
        let to_opening = |at: Vec2| {
            let openings = room.openings.iter();
            openings
                .map(|opening| at.distance_squared(*opening))
                .fold(f32::MAX, f32::min)
        };
        let deepest = (0..self.clearances.len())
            .filter(|&node| self.clearances[node] >= AROUND_THE_DEEPEST)
            .map(|node| self.place(node))
            .filter(|at| room.grounds.iter().any(|ground| ground.contains(*at)))
            .max_by(|a, b| to_opening(*a).total_cmp(&to_opening(*b)))?;
        Some(Room {
            deepest,
            is_dead_end: room.openings.len() == 1,
            is_start: room
                .grounds
                .iter()
                .any(|ground| ground.contains(Vec2::ZERO)),
        })
    }

    #[cfg(test)]
    pub fn shaped(openness: impl Fn(Vec2) -> f32, size: Vec2, margin: f32) -> Self {
        let mut maze = Self::solid(size, margin);
        maze.clearances = (0..maze.clearances.len())
            .map(|node| openness(maze.place(node)))
            .collect();
        maze.measure();
        maze
    }

    fn solid(size: Vec2, margin: f32) -> Self {
        let cells = ((size / 2.0 + margin) / SPACING).ceil() + 1.0;
        let (across, down) = (2 * cells.x as usize + 1, 2 * cells.y as usize + 1);
        Self {
            clearances: vec![-SPACING; across * down],
            across,
            down,
            corner: -cells * SPACING,
            rooms: Vec::new(),
            plan: None,
        }
    }

    /// How far `at` is from the nearest wall. Negative inside the rock.
    pub fn clearance(&self, at: Vec2) -> f32 {
        self.sample(at).0
    }

    /// The nearest place to `at` that is at least `radius` from every wall. For a
    /// `radius` of up to [`WIDEST_BODY`].
    pub fn nearest_open(&self, at: Vec2, radius: f32) -> Vec2 {
        let mut place = at;
        for _ in 0..ROUNDS_OUT_OF_THE_ROCK {
            let (clearance, uphill) = self.sample(place);
            let missing = radius - clearance;
            if missing <= SLACK {
                return place;
            }
            place += uphill.normalize_or_zero() * missing.max(SLACK);
        }
        self.nearest_roomy_node(at, radius)
    }

    fn nearest_roomy_node(&self, at: Vec2, radius: f32) -> Vec2 {
        (0..self.clearances.len())
            .filter(|&node| self.clearances[node] >= radius)
            .map(|node| self.place(node))
            .min_by(|a, b| at.distance_squared(*a).total_cmp(&at.distance_squared(*b)))
            .unwrap_or(Vec2::ZERO)
    }

    fn sample(&self, at: Vec2) -> (f32, Vec2) {
        let most = Vec2::new(self.across as f32 - 1.001, self.down as f32 - 1.001);
        let at = ((at - self.corner) / SPACING).clamp(Vec2::ZERO, most);
        let cell = at.floor();
        let Vec2 { x, y } = at - cell;
        let node = cell.y as usize * self.across + cell.x as usize;
        let (a, b) = (self.clearances[node], self.clearances[node + 1]);
        let above = node + self.across;
        let (c, d) = (self.clearances[above], self.clearances[above + 1]);
        let (low, high) = (a + (b - a) * x, c + (d - c) * x);
        let east = (b - a) * (1.0 - y) + (d - c) * y;
        (
            low + (high - low) * y,
            Vec2::new(east, high - low) / SPACING,
        )
    }

    fn place(&self, node: usize) -> Vec2 {
        let (x, y) = (node % self.across, node / self.across);
        self.corner + Vec2::new(x as f32, y as f32) * SPACING
    }

    fn neighbours(&self, node: usize) -> impl Iterator<Item = usize> {
        let (x, y) = (node % self.across, node / self.across);
        [
            (x > 0).then(|| node - 1),
            (x + 1 < self.across).then(|| node + 1),
            (y > 0).then(|| node - self.across),
            (y + 1 < self.down).then(|| node + self.across),
        ]
        .into_iter()
        .flatten()
    }

    fn dig(&mut self, plan: &Plan) {
        for shape in plan.open() {
            self.reshape(plan, shape.bounds(), |clearance, at| {
                clearance.max(shape.openness(at))
            });
        }
        for &(pillar, radius) in plan.pillars() {
            let bounds = Rect::from_center_half_size(pillar, Vec2::splat(radius));
            self.reshape(plan, bounds, |clearance, at| {
                clearance.min(at.distance(pillar) - radius)
            });
        }
    }

    fn reshape(&mut self, plan: &Plan, bounds: Rect, change: impl Fn(f32, Vec2) -> f32) {
        let bounds = bounds.inflate(4.0 * SPACING);
        let nodes = |at: Vec2| ((at - self.corner) / SPACING).max(Vec2::ZERO).as_uvec2();
        let (first, last) = (nodes(bounds.min), nodes(bounds.max));
        for y in first.y as usize..=(last.y as usize).min(self.down - 1) {
            for x in first.x as usize..=(last.x as usize).min(self.across - 1) {
                let node = y * self.across + x;
                let at = plan.unbent(self.place(node));
                self.clearances[node] = change(self.clearances[node], at);
            }
        }
    }

    fn measure(&mut self) {
        let mut distances: Vec<f32> = (0..self.clearances.len())
            .map(|node| self.distance_beside_a_wall(node))
            .collect();
        for (backwards, upwards) in [(false, false), (true, false), (false, true), (true, true)] {
            for y in 0..self.down {
                let y = if upwards { self.down - 1 - y } else { y };
                for x in 0..self.across {
                    let x = if backwards { self.across - 1 - x } else { x };
                    self.relax(&mut distances, x, y);
                }
            }
        }
        for (clearance, distance) in self.clearances.iter_mut().zip(distances) {
            *clearance = distance.copysign(*clearance);
        }
    }

    fn distance_beside_a_wall(&self, node: usize) -> f32 {
        let here = self.clearances[node];
        let mut nearest = [f32::MAX; 2];
        for neighbour in self.neighbours(node) {
            let there = self.clearances[neighbour];
            if (here < 0.0) != (there < 0.0) {
                let axis = usize::from(neighbour.abs_diff(node) != 1);
                let distance = here / (here - there) * SPACING;
                nearest[axis] = nearest[axis].min(distance.abs());
            }
        }
        match nearest {
            [f32::MAX, one] | [one, f32::MAX] => one,
            [x, y] => x * y / x.hypot(y).max(f32::EPSILON),
        }
    }

    fn relax(&self, distances: &mut [f32], x: usize, y: usize) {
        let node = y * self.across + x;
        let least = |before: Option<usize>, after: Option<usize>| {
            let at = |node: Option<usize>| node.map_or(f32::MAX, |node| distances[node]);
            at(before).min(at(after))
        };
        let beside = least(
            (x > 0).then(|| node - 1),
            (x + 1 < self.across).then(|| node + 1),
        );
        let above = least(
            (y > 0).then(|| node - self.across),
            (y + 1 < self.down).then(|| node + self.across),
        );
        let (near, far) = (beside.min(above), beside.max(above));
        if near == f32::MAX {
            return;
        }
        let apart = far - near;
        let distance = if apart >= SPACING {
            near + SPACING
        } else {
            (near + far + (2.0 * SPACING * SPACING - apart * apart).sqrt()) / 2.0
        };
        distances[node] = distances[node].min(distance);
    }

    fn fill_pockets(&mut self) -> bool {
        let is_roomy = |clearance: f32| clearance >= WIDEST_BODY + ROOM_TO_SPARE;
        let start = self.down / 2 * self.across + self.across / 2;
        let mut reached = vec![false; self.clearances.len()];
        let mut next = vec![start];
        reached[start] = true;
        while let Some(node) = next.pop() {
            for neighbour in self.neighbours(node) {
                let there = self.clearances[neighbour];
                let is_a_way = is_roomy(self.clearances[node]) || !is_roomy(there);
                if !reached[neighbour] && there > 0.0 && is_a_way {
                    reached[neighbour] = true;
                    next.push(neighbour);
                }
            }
        }
        let mut found = false;
        for (clearance, reached) in self.clearances.iter_mut().zip(reached) {
            if !reached && *clearance >= 0.0 {
                *clearance = -SPACING / 2.0;
                found = true;
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Vec2 = Vec2::new(3600.0, 1920.0);

    fn mazes() -> impl Iterator<Item = (u64, Maze)> {
        (0..30).map(|seed| (seed, Maze::new(seed, SIZE, 72.0, 6 + seed as usize % 19)))
    }

    fn reached_by(maze: &Maze, radius: f32) -> Vec<bool> {
        let start = maze.down / 2 * maze.across + maze.across / 2;
        let mut reached = vec![false; maze.clearances.len()];
        let mut next = vec![start];
        while let Some(node) = next.pop() {
            if maze.clearances[node] >= radius && !std::mem::replace(&mut reached[node], true) {
                next.extend(maze.neighbours(node));
            }
        }
        reached
    }

    #[test]
    fn the_largest_body_gets_from_the_middle_to_wherever_it_has_room() {
        for (seed, maze) in mazes() {
            let reached = reached_by(&maze, WIDEST_BODY);
            let roomy = (0..reached.len())
                .filter(|&node| maze.clearances[node] >= WIDEST_BODY + ROOM_TO_SPARE);
            let cut_off: Vec<Vec2> = roomy
                .filter(|&node| !reached[node])
                .map(|node| maze.place(node))
                .collect();
            assert!(cut_off.is_empty(), "seed {seed}: {cut_off:?}");
        }
    }

    #[test]
    fn a_large_part_of_the_ground_is_open_and_a_large_part_is_rock() {
        for (seed, maze) in mazes() {
            let open = maze.clearances.iter().filter(|it| **it > 0.0).count();
            let share = open as f32 / maze.clearances.len() as f32;
            assert!((0.45..0.8).contains(&share), "seed {seed}: {share}");
        }
    }

    #[test]
    fn another_seed_is_another_maze_and_the_same_seed_is_the_same() {
        let [a, again, b] = [1, 1, 2].map(|seed| Maze::new(seed, SIZE, 72.0, 24).clearances);
        assert!(a == again);
        assert!(a != b);
    }

    #[test]
    fn every_room_has_a_deepest_place_that_can_be_walked_to() {
        for (seed, maze) in mazes() {
            assert_eq!(maze.rooms().len(), 6 + seed as usize % 19, "seed {seed}");
            let starts = maze.rooms().iter().filter(|room| room.is_start).count();
            assert_eq!(starts, 1, "seed {seed}");
            let reached = reached_by(&maze, WIDEST_BODY);
            for room in maze.rooms() {
                let node = (0..reached.len())
                    .find(|&node| maze.place(node) == room.deepest)
                    .unwrap();
                assert!(reached[node], "seed {seed}: {room:?}");
            }
        }
    }

    #[test]
    fn a_walk_through_an_opening_leads_from_one_of_its_rooms_to_the_other() {
        for (seed, maze) in mazes() {
            let openings: Vec<[usize; 2]> = maze.openings().collect();
            let mut crossed = vec![false; openings.len()];
            for node in 0..maze.clearances.len() {
                let at = maze.place(node);
                let Some(Part::Opening(opening)) = maze.part_at(at) else {
                    continue;
                };
                if maze.clearances[node] < WIDEST_BODY {
                    continue;
                }
                crossed[opening] = true;
                for beside in maze.neighbours(node) {
                    if maze.clearances[beside] < WIDEST_BODY {
                        continue;
                    }
                    match maze.part_at(maze.place(beside)).unwrap() {
                        Part::Room(room) => {
                            assert!(openings[opening].contains(&room), "seed {seed} at {at}");
                        }
                        Part::Opening(other) => assert_eq!(opening, other, "seed {seed} at {at}"),
                    }
                }
            }
            assert!(crossed.iter().all(|it| *it), "seed {seed}");
        }
    }

    #[test]
    fn rooms_touch_only_through_openings_and_no_two_join_the_same_rooms() {
        for (seed, maze) in mazes() {
            for node in (0..maze.clearances.len()).filter(|&it| maze.clearances[it] > 0.0) {
                let Some(Part::Room(room)) = maze.part_at(maze.place(node)) else {
                    continue;
                };
                for beside in maze
                    .neighbours(node)
                    .filter(|&it| maze.clearances[it] > 0.0)
                {
                    if let Some(Part::Room(other)) = maze.part_at(maze.place(beside)) {
                        assert_eq!(room, other, "seed {seed} at {}", maze.place(node));
                    }
                }
            }
            let mut joined: Vec<[usize; 2]> = maze.openings().collect();
            joined.iter_mut().for_each(|rooms| rooms.sort_unstable());
            joined.sort_unstable();
            assert!(
                joined.windows(2).all(|pair| pair[0] != pair[1]),
                "seed {seed}"
            );
        }
    }

    #[test]
    fn the_deepest_place_of_a_room_is_in_it() {
        for (seed, maze) in mazes() {
            for (index, room) in maze.rooms().iter().enumerate() {
                let part = maze.part_at(room.deepest);
                assert_eq!(part, Some(Part::Room(index)), "seed {seed}: {room:?}");
            }
        }
    }

    #[test]
    fn the_nearest_open_place_has_room_for_the_body() {
        for (seed, maze) in mazes() {
            for node in (0..maze.clearances.len()).step_by(37) {
                let at = maze.place(node).clamp(-SIZE / 2.0, SIZE / 2.0);
                for radius in [0.0, 16.0, WIDEST_BODY] {
                    let open = maze.nearest_open(at, radius);
                    let clearance = maze.clearance(open);
                    assert!(
                        clearance >= radius - 0.1,
                        "seed {seed}: {clearance} at {at}"
                    );
                }
            }
        }
    }
}
