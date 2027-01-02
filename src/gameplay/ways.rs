//! The ways through the level that lead to the player.

use std::{cmp::Reverse, collections::BinaryHeap};

use bevy::prelude::*;

use super::{
    arena::{ARENA_SIZE, Level},
    maze::WIDEST_BODY,
    player::{self, Player},
};

const NARROWEST_BODY: f32 = 9.0;
const SPACING: f32 = 36.0;
const ROOMY: f32 = WIDEST_BODY + 2.0;
const DETOUR_AROUND_NARROWS: f32 = 3.0;
const GRAZE: f32 = 2.0;
const NOWHERE: usize = usize::MAX;

/// Keeps [`Ways`] up to date with the player while the fight is moving. May be called
/// more than once for an app.
pub fn keep_ways(app: &mut App) {
    if !app.world().contains_resource::<Ways>() {
        app.init_resource::<Ways>()
            .add_systems(Update, find_ways.in_set(super::Step::Move));
    }
}

pub fn find_ways(
    level: Res<Level>,
    player: Single<&Transform, With<Player>>,
    mut ways: ResMut<Ways>,
) {
    ways.lead_to(player.translation.truncate(), &level, level.is_changed());
}

/// How to walk from anywhere in the level to the player, and back. Knows of no way
/// until there is a player.
#[derive(Resource, Default)]
pub struct Ways {
    player: Vec2,
    origin: IVec2,
    ends: Vec<usize>,
    lengths: Vec<f32>,
    next: Vec<usize>,
}

impl Ways {
    #[cfg(test)]
    pub fn to(player: Vec2, level: &Level) -> Self {
        let mut ways = Self::default();
        ways.lead_to(player, level, true);
        ways
    }

    fn lead_to(&mut self, player: Vec2, level: &Level, is_another_level: bool) {
        self.player = player;
        let origin = (player / SPACING).round().as_ivec2();
        let ends = self.ends_near_player(level);
        let has_lost_an_end = self.ends.iter().any(|end| !ends.contains(end));
        if is_another_level || self.lengths.is_empty() || self.origin != origin || has_lost_an_end {
            self.origin = origin;
            self.ends = ends;
            self.search(level);
        }
    }

    /// Whether a body of `radius` at `from` can walk straight on until it touches the
    /// player.
    pub fn is_straight(&self, level: &Level, from: Vec2, radius: f32) -> bool {
        let contact = self.player.move_towards(from, radius + player::RADIUS);
        level.has_free_line(from, contact, radius - GRAZE)
    }

    fn ends_near_player(&self, level: &Level) -> Vec<usize> {
        let is_end_for_all = |node: &usize| {
            let at = place(*node);
            let mut bodies = [NARROWEST_BODY, WIDEST_BODY].into_iter();
            level.has_room(at, WIDEST_BODY)
                && bodies.all(|radius| self.is_straight(level, at, radius))
        };
        let ends: Vec<usize> = nodes_around(self.player, 1)
            .filter(is_end_for_all)
            .collect();
        if !ends.is_empty() {
            return ends;
        }
        nodes_around(self.player, 1)
            .filter(|&node| {
                let at = place(node);
                level.clearance(at) > 0.0 && level.has_free_line(self.player, at, 0.0)
            })
            .collect()
    }

    /// How long the way from `at` to the player is, or `None` if there is none.
    pub fn length(&self, level: &Level, at: Vec2) -> Option<f32> {
        let straight = at.distance(self.player);
        let length = self
            .around(at, 0)
            .map(|node| self.lengths[node] + at.distance(place(node)))
            .fold(f32::MAX, f32::min);
        if length < f32::MAX {
            return Some(length.max(straight));
        }
        self.entrance(level, at, 0.0)
            .map(|node| (self.lengths[node] + at.distance(place(node))).max(straight))
    }

    /// Where a body of `radius` at `from` has to head next on its way to the player.
    /// `None` if there is no way.
    pub fn step_to_player(&self, level: &Level, from: Vec2, radius: f32) -> Option<Vec2> {
        let radius = radius - GRAZE;
        let mut node = self.entrance(level, from, radius)?;
        loop {
            let next = self.next[node];
            if next == NOWHERE {
                return Some(place(node));
            }
            if !level.has_free_line(from, place(next), radius) {
                let is_there = from.distance(place(node)) < GRAZE;
                return Some(place(if is_there { next } else { node }));
            }
            node = next;
        }
    }

    /// Where the player, a body of `radius`, has to head next on their way to `target`.
    /// `None` if there is no way.
    pub fn step_from_player(&self, level: &Level, target: Vec2, radius: f32) -> Option<Vec2> {
        let radius = radius - GRAZE;
        let is_near = |place| level.has_free_line(self.player, place, radius);
        if is_near(target) {
            return Some(target);
        }
        let mut node = self
            .entrance(level, target, radius)
            .or_else(|| self.entrance(level, target, 0.0))?;
        while !is_near(place(node)) {
            match self.next[node] {
                NOWHERE => break,
                next if self.player.distance(place(next)) < GRAZE => break,
                next => node = next,
            }
        }
        Some(place(node))
    }

    fn entrance(&self, level: &Level, from: Vec2, radius: f32) -> Option<usize> {
        self.around(from, 1)
            .filter(|&node| level.has_free_line(from, place(node), radius))
            .min_by(|&a, &b| {
                let length = |node: usize| self.lengths[node] + from.distance(place(node));
                length(a).total_cmp(&length(b))
            })
    }

    fn around(&self, at: Vec2, further: i32) -> impl Iterator<Item = usize> {
        nodes_around(at, further).filter(|&node| {
            self.lengths
                .get(node)
                .is_some_and(|length| *length < f32::MAX)
        })
    }

    fn search(&mut self, level: &Level) {
        let clearances: Vec<f32> = (0..nodes().element_product() as usize)
            .map(|node| level.clearance(place(node)))
            .collect();
        self.lengths.clear();
        self.lengths.resize(clearances.len(), f32::MAX);
        self.next.clear();
        self.next.resize(clearances.len(), NOWHERE);

        let mut open = BinaryHeap::new();
        for &node in &self.ends {
            self.lengths[node] = place(node).distance(self.player);
            open.push(Reverse((self.lengths[node] as u32, node)));
        }
        while let Some(Reverse((length, node))) = open.pop() {
            if length > self.lengths[node] as u32 {
                continue;
            }
            for neighbour in neighbours(node) {
                let (here, there) = (clearances[node], clearances[neighbour]);
                let leaves_a_narrow = here < ROOMY && there >= ROOMY;
                if there <= 0.0 || leaves_a_narrow {
                    continue;
                }
                let far = place(node).distance(place(neighbour));
                let middle = place(node).midpoint(place(neighbour));
                if here + there < far && level.clearance(middle) <= 0.0 {
                    continue;
                }
                let is_narrow = there < ROOMY
                    || here.min(there) < ROOMY + far / 2.0
                        && !level.has_free_line(place(node), place(neighbour), WIDEST_BODY - GRAZE);
                let detour = if is_narrow {
                    DETOUR_AROUND_NARROWS
                } else {
                    1.0
                };
                let through = self.lengths[node] + far * detour;
                if through < self.lengths[neighbour] {
                    self.lengths[neighbour] = through;
                    self.next[neighbour] = node;
                    open.push(Reverse((through as u32, neighbour)));
                }
            }
        }
    }
}

fn nodes() -> IVec2 {
    2 * middle_node() + 1
}

fn middle_node() -> IVec2 {
    (ARENA_SIZE / 2.0 / SPACING).as_ivec2()
}

fn node_at(cell: IVec2) -> Option<usize> {
    let nodes = nodes();
    let is_one = cell.cmpge(IVec2::ZERO).all() && cell.cmplt(nodes).all();
    is_one.then(|| (cell.y * nodes.x + cell.x) as usize)
}

fn cell_of(node: usize) -> IVec2 {
    let across = nodes().x;
    IVec2::new(node as i32 % across, node as i32 / across)
}

fn place(node: usize) -> Vec2 {
    (cell_of(node) - middle_node()).as_vec2() * SPACING
}

fn neighbours(node: usize) -> impl Iterator<Item = usize> {
    let cell = cell_of(node);
    [
        IVec2::X,
        IVec2::NEG_X,
        IVec2::Y,
        IVec2::NEG_Y,
        IVec2::ONE,
        IVec2::NEG_ONE,
        IVec2::new(1, -1),
        IVec2::new(-1, 1),
    ]
    .into_iter()
    .filter_map(move |step| node_at(cell + step))
}

fn nodes_around(at: Vec2, further: i32) -> impl Iterator<Item = usize> {
    let first = (at / SPACING).floor().as_ivec2() + middle_node() - further;
    let side = 2 + 2 * further;
    (0..side)
        .flat_map(move |y| (0..side).map(move |x| IVec2::new(x, y)))
        .filter_map(move |step| node_at(first + step))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_around_a_wall_is_longer_than_the_straight_line() {
        let level = Level::with_a_wall_from_100_to_160_open_around_y_250();
        let ways = Ways::to(Vec2::ZERO, &level);
        let length = |at| ways.length(&level, at).unwrap();
        assert!((length(Vec2::new(-400.0, 0.0)) - 400.0).abs() < 20.0);
        assert!(length(Vec2::new(200.0, 0.0)) > 450.0);
    }

    #[test]
    fn steps_lead_the_largest_body_to_the_player_and_the_player_to_any_place() {
        for seed in 0..20 {
            let level = Level::with_maze(seed);
            let to_player = Ways::to(Vec2::ZERO, &level);
            for index in 0..30 {
                let around = Vec2::from_angle(index as f32) * Vec2::new(1700.0, 900.0);
                let start = level.clamp(around * (index as f32 / 30.0), WIDEST_BODY);
                let mut at = start;
                for _ in 0..200 {
                    let next = to_player.step_to_player(&level, at, WIDEST_BODY).unwrap();
                    at = level.walk(at, next, WIDEST_BODY);
                }
                assert!(at.length() < 3.0 * SPACING, "seed {seed}: {start} to {at}");

                if index % 10 != 9 {
                    continue;
                }
                let mut player = Vec2::ZERO;
                for _ in 0..60 {
                    if player.distance(start) < 2.0 {
                        break;
                    }
                    let ways = Ways::to(player, &level);
                    let next = ways.step_from_player(&level, start, 16.0).unwrap();
                    player = level.walk(player, next, 16.0);
                }
                assert!(
                    player.distance(start) < 2.0,
                    "seed {seed}: {player} instead of {start}"
                );
            }
        }
    }
}
