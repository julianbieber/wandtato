//! Lays out rooms and the openings between them, as shapes.

use std::ops::Range;

use bevy::prelude::*;

const WALL: f32 = 66.0;
const EDGE: f32 = 28.0;
const WARP: f32 = 13.0;

const USUAL_ROOMS: f32 = 22.0;
const LARGEST_ROOM: f32 = 960.0;
const LARGE_ROOM: f32 = 680.0;
const LEAST_ROOM: f32 = 400.0;
const CORRIDOR: Range<f32> = 225.0..270.0;
const CORRIDORS: f32 = 0.3;
const LONGEST_CORRIDOR: f32 = 1250.0;

const JOINED: usize = 3;
const LARGEST_JOINED: f32 = 1_000_000.0;
const OPENING: Range<f32> = 62.0..95.0;
const LOOPS: f32 = 0.25;
const LEAST_LOOPS: usize = 2;
const DEAD_ENDS: usize = 3;
const FEW_ROOMS: usize = 12;
const LEAST_LOOPS_OF_FEW: usize = 1;
const DEAD_ENDS_OF_FEW: usize = 2;

const START_ROOM: f32 = 170.0;
const CORNER_OF_A_SINGLE_ROOM: f32 = 0.42;
const PILLARS: f32 = 0.7;
const PILLAR: Range<f32> = 32.0..62.0;
const AROUND_A_PILLAR: f32 = 95.0;

/// A layout of rooms. Every room can be reached from every other.
pub struct Plan {
    open: Vec<Shape>,
    pillars: Vec<(Vec2, f32)>,
    bends: [Vec2; 2],
    rooms: Vec<PlannedRoom>,
    openings: Vec<PlannedOpening>,
}

/// What of a maze a place belongs to, by its index.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Room(usize),
    /// The way through the wall between two rooms, up to where either begins.
    Opening(usize),
}

/// One room of a [`Plan`], before its straight lines are bent.
pub struct PlannedRoom {
    /// What it covers, the walls around it included.
    pub grounds: Vec<Rect>,
    /// The middles of the openings that lead into it.
    pub openings: Vec<Vec2>,
}

struct PlannedOpening {
    rooms: [usize; 2],
    shape: Shape,
}

struct Sizes {
    largest: f32,
    large: f32,
    least: f32,
    longest_corridor: f32,
    largest_joined: f32,
}

impl Sizes {
    fn for_rooms(rooms: usize) -> Self {
        let area = USUAL_ROOMS / rooms as f32;
        let length = area.sqrt();
        Self {
            largest: LARGEST_ROOM * length,
            large: LARGE_ROOM * length,
            least: LEAST_ROOM * length,
            longest_corridor: LONGEST_CORRIDOR * length,
            largest_joined: LARGEST_JOINED * area,
        }
    }
}

struct Leaf {
    ground: Rect,
    room: usize,
    shape: Shape,
}

struct Border {
    rooms: [usize; 2],
    from: Vec2,
    to: Vec2,
}

struct Layout {
    leaves: Vec<Leaf>,
    gaps: Vec<Shape>,
    opened: Vec<Border>,
}

impl Layout {
    fn new(dice: &mut Dice, size: Vec2, rooms: usize) -> Self {
        loop {
            let layout = Self::draw(dice, size, rooms);
            if layout.rooms().len() == rooms
                && layout.is_connected()
                && layout.dead_ends() >= least_dead_ends(rooms)
                && layout.loops() >= least_loops(rooms)
            {
                return layout;
            }
        }
    }

    fn draw(dice: &mut Dice, size: Vec2, rooms: usize) -> Self {
        let sizes = Sizes::for_rooms(rooms);
        let mut leaves = Vec::new();
        let ground = Rect::from_center_size(Vec2::ZERO, size - 2.0 * EDGE + WALL);
        divide(ground, &sizes, dice, &mut leaves);
        let mut borders = borders(&leaves);
        dice.shuffle(&mut borders);
        let gaps = join(&mut leaves, &mut borders, &sizes, dice);
        let opened = connect(&leaves, borders, rooms, dice);
        Self {
            leaves,
            gaps,
            opened,
        }
    }

    fn rooms(&self) -> Vec<usize> {
        let mut rooms: Vec<usize> = self.leaves.iter().map(|leaf| leaf.room).collect();
        rooms.sort_unstable();
        rooms.dedup();
        rooms
    }

    fn openings_of(&self, room: usize) -> impl Iterator<Item = usize> {
        let opened = self.opened.iter().enumerate();
        opened
            .filter(move |(_, border)| border.rooms.contains(&room))
            .map(|(index, _)| index)
    }

    fn is_connected(&self) -> bool {
        let rooms = self.rooms();
        let mut reached = vec![rooms[0]];
        let mut index = 0;
        while let Some(&room) = reached.get(index) {
            for opening in self.openings_of(room) {
                for beside in self.opened[opening].rooms {
                    if !reached.contains(&beside) {
                        reached.push(beside);
                    }
                }
            }
            index += 1;
        }
        reached.len() == rooms.len()
    }

    fn dead_ends(&self) -> usize {
        let rooms = self.rooms().into_iter();
        rooms
            .filter(|&room| self.openings_of(room).count() == 1)
            .count()
    }

    fn loops(&self) -> usize {
        (self.opened.len() + 1).saturating_sub(self.rooms().len())
    }
}

fn least_dead_ends(rooms: usize) -> usize {
    if rooms < FEW_ROOMS {
        DEAD_ENDS_OF_FEW
    } else {
        DEAD_ENDS
    }
}

fn least_loops(rooms: usize) -> usize {
    if rooms < FEW_ROOMS {
        LEAST_LOOPS_OF_FEW
    } else {
        LEAST_LOOPS
    }
}

impl Plan {
    /// A layout of exactly `rooms` rooms. Always leaves the origin open and some room
    /// around it.
    pub fn new(seed: u64, size: Vec2, rooms: usize) -> Self {
        let mut dice = Dice(seed);
        loop {
            let layout = Layout::new(&mut dice, size, rooms);
            let plan = Self::of(layout, &mut dice);
            if plan.openness(Vec2::ZERO) >= START_ROOM {
                return plan;
            }
        }
    }

    /// A layout of one empty room without openings, which covers `size` around the origin,
    /// the walls around it included.
    pub fn single_room(seed: u64, size: Vec2) -> Self {
        let mut dice = Dice(seed);
        let ground = Rect::from_center_size(Vec2::ZERO, size);
        let area = ground.inflate(-WALL / 2.0);
        Self {
            open: vec![Shape::Rounded {
                area,
                corner: area.size().min_element() * CORNER_OF_A_SINGLE_ROOM,
            }],
            pillars: Vec::new(),
            bends: [dice.point(), dice.point()],
            rooms: vec![PlannedRoom {
                grounds: vec![ground],
                openings: Vec::new(),
            }],
            openings: Vec::new(),
        }
    }

    fn of(layout: Layout, dice: &mut Dice) -> Self {
        let mut open = layout.gaps.clone();
        let openings: Vec<Shape> = layout
            .opened
            .iter()
            .map(|border| opening(border, &layout.leaves, dice))
            .collect();
        let names = layout.rooms();
        let index = |room| names.iter().position(|name| *name == room);
        let planned_openings = layout
            .opened
            .iter()
            .zip(&openings)
            .map(|(border, shape)| PlannedOpening {
                rooms: border
                    .rooms
                    .map(|room| index(room).expect("an opening joins rooms of its layout")),
                shape: *shape,
            })
            .collect();
        let rooms = names
            .iter()
            .map(|&room| PlannedRoom {
                grounds: layout
                    .leaves
                    .iter()
                    .filter(|leaf| leaf.room == room)
                    .map(|leaf| leaf.ground)
                    .collect(),
                openings: layout
                    .openings_of(room)
                    .map(|opening| openings[opening].bounds().center())
                    .collect(),
            })
            .collect();
        open.extend(openings);
        open.extend(layout.leaves.iter().map(|leaf| leaf.shape));

        let mut plan = Self {
            open,
            pillars: Vec::new(),
            bends: [dice.point(), dice.point()],
            rooms,
            openings: planned_openings,
        };
        for leaf in &layout.leaves {
            plan.raise_pillars(leaf.ground, dice);
        }
        plan
    }

    pub fn rooms(&self) -> &[PlannedRoom] {
        &self.rooms
    }

    /// The rooms that each opening joins. No two openings join the same two.
    pub fn joined_rooms(&self) -> impl Iterator<Item = [usize; 2]> {
        self.openings.iter().map(|opening| opening.rooms)
    }

    /// What an open place `at` in the maze belongs to. Of a place inside the rock it
    /// names whichever part is there. `None` beyond the rooms.
    pub fn part_at(&self, at: Vec2) -> Option<Part> {
        let at = self.unbent(at);
        let room_within = |walls: f32| {
            self.rooms.iter().position(|room| {
                let mut grounds = room.grounds.iter();
                grounds.any(|ground| ground.inflate(-walls).contains(at))
            })
        };
        let opening = || {
            let mut openings = self.openings.iter();
            openings.position(|opening| opening.shape.openness(at) >= 0.0)
        };
        room_within(WALL / 2.0)
            .map(Part::Room)
            .or_else(|| opening().map(Part::Opening))
            .or_else(|| room_within(0.0).map(Part::Room))
    }

    /// The open shapes. What is in none of them is rock.
    pub fn open(&self) -> &[Shape] {
        &self.open
    }

    /// The rocks that stand inside the open shapes, as their places and radii.
    pub fn pillars(&self) -> &[(Vec2, f32)] {
        &self.pillars
    }

    /// Where the shapes have what is found at `at` in the maze: their straight lines
    /// are bent there.
    pub fn unbent(&self, at: Vec2) -> Vec2 {
        let [a, b] = self.bends;
        let x = (at.y / 71.0 + a.x).sin() + 0.6 * (at.x / 53.0 + at.y / 131.0 + a.y).sin();
        let y = (at.x / 79.0 + b.x).sin() + 0.6 * (at.y / 57.0 - at.x / 117.0 + b.y).sin();
        at + Vec2::new(x, y) * WARP / 1.6
    }

    fn openness(&self, at: Vec2) -> f32 {
        let walls = self.open.iter().map(|shape| shape.openness(at));
        let pillars = self
            .pillars
            .iter()
            .map(|(pillar, radius)| at.distance(*pillar) - radius);
        pillars.fold(walls.fold(f32::MIN, f32::max), f32::min)
    }

    fn raise_pillars(&mut self, ground: Rect, dice: &mut Dice) {
        if !dice.chance(PILLARS) {
            return;
        }
        let radius = dice.between(PILLAR);
        let half = ground.half_size();
        let spots: Vec<Vec2> = match dice.below(4) {
            0 => vec![Vec2::ZERO],
            1 => [-1.0, 1.0].map(|side| half * side * 0.4).to_vec(),
            2 => [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
                .map(|(x, y)| half * Vec2::new(x, y) * 0.42)
                .to_vec(),
            _ => (0..3)
                .map(|_| half * (dice.point() / 50.0 - 1.0) * 0.7)
                .collect(),
        };
        for spot in spots {
            let at = ground.center() + spot;
            let radius = radius * dice.between(0.8..1.25);
            if self.openness(at) >= radius + AROUND_A_PILLAR && at.length() >= radius + START_ROOM {
                self.pillars.push((at, radius));
            }
        }
    }
}

#[derive(Clone, Copy)]
pub enum Shape {
    Rounded {
        area: Rect,
        corner: f32,
    },
    Cut {
        area: Rect,
        corner: f32,
    },
    Passage {
        from: Vec2,
        to: Vec2,
        half_width: f32,
    },
}

impl Shape {
    /// What holds all of it.
    pub fn bounds(&self) -> Rect {
        match *self {
            Self::Rounded { area, .. } | Self::Cut { area, .. } => area,
            Self::Passage {
                from,
                to,
                half_width,
            } => Rect::from_corners(from, to).inflate(half_width),
        }
    }

    /// How far inside it `at` is, negative outside. Less than the distance to its edge
    /// in places.
    pub fn openness(&self, at: Vec2) -> f32 {
        match *self {
            Self::Rounded { area, corner } => {
                let beyond = (at - area.center()).abs() - area.half_size() + corner;
                corner - beyond.max(Vec2::ZERO).length() - beyond.max_element().min(0.0)
            }
            Self::Cut { area, corner } => {
                let to_sides = area.half_size() - (at - area.center()).abs();
                let to_cut = (to_sides.element_sum() - corner) * std::f32::consts::FRAC_1_SQRT_2;
                to_sides.min_element().min(to_cut)
            }
            Self::Passage {
                from,
                to,
                half_width,
            } => {
                let along = to - from;
                let share = (at - from).dot(along) / along.length_squared().max(f32::EPSILON);
                half_width - at.distance(from + along * share.clamp(0.0, 1.0))
            }
        }
    }
}

fn divide(ground: Rect, sizes: &Sizes, dice: &mut Dice, leaves: &mut Vec<Leaf>) {
    let size = ground.size();
    let is_wide = size.x >= size.y;
    let (long, short) = (size.max_element(), size.min_element());
    let is_corridor = short < sizes.least;
    let largest = if is_corridor {
        sizes.longest_corridor
    } else {
        sizes.largest
    };
    let fits = long <= largest;
    if fits && (is_corridor || long < 2.0 * sizes.least || long <= sizes.large && dice.chance(0.6))
    {
        leaves.push(Leaf {
            ground,
            room: leaves.len(),
            shape: shape(ground, is_corridor, dice),
        });
        return;
    }
    let share = if !is_corridor && short > sizes.large && dice.chance(CORRIDORS) {
        let near = dice.between(CORRIDOR) / long;
        if dice.chance(0.5) { near } else { 1.0 - near }
    } else {
        let least = (sizes.least / long).min(0.5);
        dice.between(least.max(0.3)..(1.0 - least).min(0.7) + 0.001)
    };
    let (mut one, mut other) = (ground, ground);
    if is_wide {
        one.max.x = ground.min.x + long * share;
        other.min.x = one.max.x;
    } else {
        one.max.y = ground.min.y + long * share;
        other.min.y = one.max.y;
    }
    divide(one, sizes, dice, leaves);
    divide(other, sizes, dice, leaves);
}

fn shape(ground: Rect, is_corridor: bool, dice: &mut Dice) -> Shape {
    let area = ground.inflate(-WALL / 2.0);
    let short = area.size().min_element();
    match dice.below(5) {
        0 => Shape::Rounded { area, corner: 40.0 },
        _ if is_corridor => Shape::Rounded {
            area,
            corner: short / 2.0,
        },
        1 | 2 => Shape::Cut {
            area,
            corner: short * dice.between(0.25..0.55),
        },
        _ => Shape::Rounded {
            area,
            corner: short * dice.between(0.25..0.5),
        },
    }
}

fn borders(leaves: &[Leaf]) -> Vec<Border> {
    let mut borders = Vec::new();
    for (index, a) in leaves.iter().enumerate() {
        for b in &leaves[..index] {
            let shared = Rect {
                min: a.ground.min.max(b.ground.min),
                max: a.ground.max.min(b.ground.max),
            };
            let size = shared.max - shared.min;
            let least = WALL + 2.0 * OPENING.start;
            if size.min_element().abs() < 1.0 && size.max_element() >= least {
                borders.push(Border {
                    rooms: [a.room, b.room],
                    from: shared.min,
                    to: shared.max,
                });
            }
        }
    }
    borders
}

fn join(
    leaves: &mut [Leaf],
    borders: &mut Vec<Border>,
    sizes: &Sizes,
    dice: &mut Dice,
) -> Vec<Shape> {
    let area = |leaves: &[Leaf], room: usize| -> f32 {
        let parts = leaves.iter().filter(|leaf| leaf.room == room);
        parts.map(|leaf| leaf.ground.size().element_product()).sum()
    };
    let mut gaps = Vec::new();
    for index in 0..borders.len() {
        let Border { rooms, from, to } = borders[index];
        let [kept, gone] = rooms;
        let joined = area(leaves, kept) + area(leaves, gone);
        if gaps.len() == JOINED || kept == gone || joined > sizes.largest_joined {
            continue;
        }
        let along = (to - from).normalize_or_zero();
        let inset = along * (WALL / 2.0 + dice.between(20.0..60.0));
        let (from, to) = (from + inset, to - inset);
        if (to - from).dot(along) < 2.0 * OPENING.end {
            continue;
        }
        let aside = along.perp().abs() * (WALL / 2.0 + 60.0);
        gaps.push(Shape::Rounded {
            area: Rect::from_corners(from - aside, to + aside),
            corner: 30.0,
        });
        for leaf in leaves.iter_mut().filter(|leaf| leaf.room == gone) {
            leaf.room = kept;
        }
        for border in borders.iter_mut() {
            for room in border.rooms.iter_mut().filter(|room| **room == gone) {
                *room = kept;
            }
        }
    }
    borders.retain(|border| border.rooms[0] != border.rooms[1]);
    gaps
}

fn connect(leaves: &[Leaf], borders: Vec<Border>, rooms: usize, dice: &mut Dice) -> Vec<Border> {
    let mut region: Vec<usize> = (0..leaves.len()).collect();
    let mut openings = vec![0; leaves.len()];
    let mut opened = Vec::new();
    let mut closed = Vec::new();
    for border in borders {
        let [a, b] = border.rooms;
        let (kept, gone) = (region[a], region[b]);
        if kept == gone {
            closed.push(border);
            continue;
        }
        for region in region.iter_mut().filter(|region| **region == gone) {
            *region = kept;
        }
        openings[a] += 1;
        openings[b] += 1;
        opened.push(border);
    }

    let start = leaves
        .iter()
        .find(|leaf| leaf.ground.contains(Vec2::ZERO))
        .map(|leaf| leaf.room);
    let mut loops = 0;
    let mut dead_ends = openings.iter().filter(|count| **count == 1).count();
    for border in closed {
        let ended = border.rooms.map(|room| openings[room] == 1);
        let lost = ended.into_iter().filter(|ended| *ended).count();
        let frees_the_start = border
            .rooms
            .iter()
            .any(|room| Some(*room) == start && openings[*room] == 1);
        let is_known = opened.iter().any(|other| {
            other.rooms == border.rooms || other.rooms == [border.rooms[1], border.rooms[0]]
        });
        let is_wanted = dice.chance(LOOPS) || loops < least_loops(rooms);
        let leaves_dead_ends = dead_ends - lost >= least_dead_ends(rooms);
        if is_known || !frees_the_start && !(is_wanted && leaves_dead_ends) {
            continue;
        }
        loops += 1;
        dead_ends -= lost;
        for room in border.rooms {
            openings[room] += 1;
        }
        opened.push(border);
    }
    opened
}

fn opening(border: &Border, leaves: &[Leaf], dice: &mut Dice) -> Shape {
    let along = (border.to - border.from).normalize_or_zero();
    let length = border.from.distance(border.to);
    let half_width = dice
        .between(OPENING)
        .min((length - WALL) / 2.0)
        .max(OPENING.start);
    let near = WALL / 2.0 + half_width;
    let middle = border.from + along * dice.between(near..(length - near).max(near + 0.001));
    let openness = |at: Vec2| {
        let shapes = leaves.iter().filter(|leaf| leaf.ground.contains(at));
        shapes
            .map(|leaf| leaf.shape.openness(at))
            .fold(f32::MIN, f32::max)
    };
    let far_enough = |aside: Vec2| {
        let mut depth = WALL / 2.0;
        let mut open = openness(middle + aside * depth);
        while open < half_width {
            let further = openness(middle + aside * (depth + 10.0));
            if further <= open && open > 0.0 {
                break;
            }
            open = further;
            depth += 10.0;
        }
        middle + aside * depth
    };
    let aside = along.perp();
    Shape::Passage {
        from: far_enough(aside),
        to: far_enough(-aside),
        half_width,
    }
}

/// Chance that repeats itself for the same seed.
pub struct Dice(pub u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let bits = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        bits ^ (bits >> 31)
    }

    fn below(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }

    pub fn between(&mut self, range: Range<f32>) -> f32 {
        let share = (self.next() >> 40) as f32 / (1 << 24) as f32;
        range.start + (range.end - range.start) * share
    }

    /// Whether it happens this time, which it does in a `share` of all cases.
    pub fn chance(&mut self, share: f32) -> bool {
        self.between(0.0..1.0) < share
    }

    fn point(&mut self) -> Vec2 {
        Vec2::new(self.between(0.0..100.0), self.between(0.0..100.0))
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for index in (1..items.len()).rev() {
            items.swap(index, self.below(index + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Vec2 = Vec2::new(3600.0, 1920.0);

    #[test]
    fn a_layout_has_the_rooms_asked_for_with_dead_ends_and_loops() {
        for rooms in 6..=24 {
            for seed in 0..40 {
                let layout = Layout::new(&mut Dice(seed), SIZE, rooms);
                assert_eq!(layout.rooms().len(), rooms, "seed {seed}");
                assert!(layout.is_connected(), "{rooms} rooms, seed {seed}");
                assert!(layout.dead_ends() >= 2, "{rooms} rooms, seed {seed}");
                assert!(layout.loops() >= 1, "{rooms} rooms, seed {seed}");
            }
        }
    }

    #[test]
    fn rooms_of_a_layout_differ_in_size() {
        let differing = (0..50).filter(|&seed| {
            let layout = Layout::new(&mut Dice(seed), SIZE, 24);
            let areas = layout
                .leaves
                .iter()
                .map(|leaf| leaf.ground.size().element_product());
            let (least, most) = areas.fold((f32::MAX, 0.0_f32), |(least, most), area| {
                (least.min(area), most.max(area))
            });
            most > 2.0 * least
        });
        assert_eq!(differing.count(), 50);
    }
}
