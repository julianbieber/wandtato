//! Matter at rest: grains stacked in columns on a grid of cells, kept by place, so that
//! only places where something lies take memory.

use std::collections::VecDeque;

use bevy::{
    platform::collections::{HashMap, HashSet},
    prelude::*,
};

use super::{Grain, Matter};
use crate::gameplay::arena::Level;

/// The width of a cell, which holds one grain beside the next.
pub const CELL: f32 = 2.0;
/// How many cells a chunk has along each side.
pub const CHUNK: i32 = 64;
/// The most grains that lie on top of each other in one cell.
pub const HIGHEST: usize = 7;

const MOST_CHANGES: usize = 20_000;
const STEEPER_ONCE_PACKED: usize = 2;
const MOST_ROLLS: usize = 96;
const MOST_LEFT: usize = 20_000;
const WIDEST_HEAP: i32 = 40;
pub const WIDEST_GAP: i32 = 2;
const AROUND: [IVec2; 8] = [
    IVec2::new(1, 0),
    IVec2::new(0, 1),
    IVec2::new(-1, 0),
    IVec2::new(0, -1),
    IVec2::new(1, 1),
    IVec2::new(-1, 1),
    IVec2::new(-1, -1),
    IVec2::new(1, -1),
];

#[derive(Default)]
pub struct Lying {
    chunks: HashMap<IVec2, Box<[Column]>>,
    oldest_first: VecDeque<IVec2>,
    count: usize,
    grass: usize,
    disturbed: VecDeque<IVec2>,
    changed: Changes,
}

/// Where the ground looks different than before.
pub enum Changes {
    Everywhere,
    /// May name a cell more than once.
    In(Vec<IVec2>),
}

impl Default for Changes {
    fn default() -> Self {
        Self::In(Vec::new())
    }
}

impl Changes {
    fn add(&mut self, cell: IVec2) {
        match self {
            Self::In(cells) if cells.len() < MOST_CHANGES => cells.push(cell),
            _ => *self = Self::Everywhere,
        }
    }
}

/// The grains of one cell, from the ground up. The lowest has lain there longest, but for
/// water and ice, which are always on top.
#[derive(Clone, Copy, Default)]
pub struct Column {
    grains: [Option<Grain>; HIGHEST],
    left: u16,
}

impl Column {
    pub fn height(&self) -> usize {
        self.grains.iter().flatten().count()
    }

    pub fn top(&self) -> Option<Grain> {
        self.grains.iter().flatten().last().copied()
    }

    /// Whether water lies here in the open.
    pub fn is_wet(&self) -> bool {
        self.top().is_some_and(|it| it.matter == Matter::Water)
    }

    /// Whether ice lies here in the open.
    pub fn is_icy(&self) -> bool {
        self.top().is_some_and(|it| it.matter == Matter::Ice)
    }

    /// Whether water or ice lies here in the open.
    pub fn is_wet_or_icy(&self) -> bool {
        self.is_wet() || self.is_icy()
    }

    /// Whether fire burns here that nothing smothers.
    pub fn is_aflame(&self) -> bool {
        self.matter_in_the_open() == Some(Matter::Fire)
    }

    /// Whether what lies here in the open can set other grains alight.
    pub fn is_hot(&self) -> bool {
        self.matter_in_the_open()
            .is_some_and(|matter| matter.glows_for().is_some())
    }

    fn matter_in_the_open(&self) -> Option<Matter> {
        let grain = self.grains[self.place_in_the_open()?]?;
        Some(grain.matter)
    }

    fn place_in_the_open(&self) -> Option<usize> {
        self.grains
            .iter()
            .rposition(|grain| grain.is_some_and(|it| !it.matter.lets_fire_through()))
    }
}

impl Lying {
    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.count
    }

    /// How many grains [`Lying::remove_oldest`] can take away: all but the grass.
    pub fn removable(&self) -> usize {
        self.count - self.grass
    }

    #[cfg(test)]
    pub fn cells(&self) -> impl Iterator<Item = IVec2> {
        self.chunks.iter().flat_map(|(chunk, columns)| {
            columns.iter().enumerate().flat_map(move |(index, column)| {
                let index = index as i32;
                let cell = chunk * CHUNK + IVec2::new(index % CHUNK, index / CHUNK);
                std::iter::repeat_n(cell, column.height())
            })
        })
    }

    pub fn column(&self, cell: IVec2) -> Column {
        let (chunk, index) = place(cell);
        self.chunks
            .get(&chunk)
            .map_or(Column::default(), |columns| columns[index])
    }

    /// The columns of a chunk, row by row from its lowest corner, or `None` if nothing
    /// has ever lain there.
    pub fn chunk(&self, chunk: IVec2) -> Option<&[Column]> {
        self.chunks.get(&chunk).map(|columns| &**columns)
    }

    /// What has changed since this was last asked.
    pub fn take_changes(&mut self) -> Changes {
        std::mem::take(&mut self.changed)
    }

    /// Lays `grain` down at `at`, beneath any water or ice there, or where it rolls from
    /// there because the place is taken: downhill, towards `heading` where it is equally
    /// steep, and off the top of a heap that is as high as can be. Returns the cell it came
    /// to lie in, or `None` if there was room nowhere near.
    pub fn rest(&mut self, grain: Grain, at: Vec2, heading: Vec2, level: &Level) -> Option<IVec2> {
        let steepest = grain.matter.traits().steepest;
        let mut cell = cell_at(at);
        for _ in 0..MOST_ROLLS {
            let height = self.column(cell).height();
            let (lowest, below) = AROUND
                .into_iter()
                .filter(|step| is_inside(cell + step, level))
                .map(|step| (self.column(cell + step).height(), step))
                .min_by(|(a, to_a), (b, to_b)| {
                    let ahead = |step: &IVec2| step.as_vec2().normalize().dot(heading);
                    a.cmp(b).then(ahead(to_b).total_cmp(&ahead(to_a)))
                })?;
            if height < HIGHEST && height < lowest + steepest {
                self.put(grain, cell);
                return Some(cell);
            }
            cell = if lowest < height {
                cell + below
            } else {
                self.nearest_room(cell, level)?
            };
        }
        None
    }

    fn nearest_room(&self, full: IVec2, level: &Level) -> Option<IVec2> {
        (1..=WIDEST_HEAP).find_map(|away| {
            let along = -away..=away;
            along
                .flat_map(|by| [(by, away), (by, -away), (away, by), (-away, by)])
                .map(|(x, y)| full + IVec2::new(x, y))
                .filter(|cell| is_inside(*cell, level) && self.column(*cell).height() < HIGHEST)
                .min_by_key(|cell| cell.distance_squared(full))
        })
    }

    /// Lays `grain` on top of what lies in `cell`, but beneath any water or ice, if there
    /// is room, without letting it roll.
    pub fn grow(&mut self, grain: Grain, cell: IVec2) {
        self.put(grain, cell);
    }

    /// Sets the grain alight that lies in the open in `cell`. Returns how hot it then
    /// is, or `None` if nothing there can burn.
    pub fn ignite(&mut self, cell: IVec2) -> Option<f32> {
        let column = self.column(cell);
        let place = column.place_in_the_open()?;
        let matter = column.grains[place]?.matter;
        let heat = matter.traits().fuel?;
        if let Some(grain) = &mut self.column_mut(cell).grains[place] {
            grain.matter = Matter::Fire;
        }
        if matter == Matter::Grass {
            self.grass -= 1;
            self.oldest_first.push_back(cell);
        }
        Some(heat)
    }

    /// Ends the glow of a grain of `matter` in `cell`.
    pub fn turn_to_ash(&mut self, cell: IVec2, matter: Matter) {
        let glowing = self
            .column_mut(cell)
            .grains
            .iter_mut()
            .flatten()
            .find(|grain| grain.matter == matter);
        if let Some(glowing) = glowing {
            glowing.matter = Matter::Ash;
        }
    }

    /// Turns all that glows or could burn in `cell` to ash.
    pub fn spoil(&mut self, cell: IVec2) {
        let can_burn = |grain: &Grain| {
            grain.matter.traits().fuel.is_some() || grain.matter.glows_for().is_some()
        };
        if !self.column(cell).grains.iter().flatten().any(can_burn) {
            return;
        }
        let mut grass = 0;
        let grains = self.column_mut(cell).grains.iter_mut().flatten();
        for grain in grains.filter(|grain| can_burn(grain)) {
            grass += usize::from(grain.matter == Matter::Grass);
            grain.matter = Matter::Ash;
        }
        self.grass -= grass;
        self.oldest_first.extend(std::iter::repeat_n(cell, grass));
    }

    /// Takes the water and ice out of `cell`. Returns how many grains it was.
    pub fn take_water(&mut self, cell: IVec2) -> usize {
        let mut taken = 0;
        while self.column(cell).is_wet_or_icy() {
            self.lift(cell);
            taken += 1;
        }
        taken
    }

    /// Makes every grain of `from` in `cell` one of `to`.
    pub fn turn(&mut self, cell: IVec2, from: Matter, to: Matter) {
        let grains = self.column_mut(cell).grains.iter_mut().flatten();
        for grain in grains.filter(|grain| grain.matter == from) {
            grain.matter = to;
        }
    }

    /// Takes away the grain that has lain longest. Grass stays.
    pub fn remove_oldest(&mut self) {
        while let Some(cell) = self.oldest_first.pop_front() {
            let column = self.column_mut(cell);
            if column.left > 0 {
                column.left -= 1;
                continue;
            }
            let oldest = column
                .grains
                .iter()
                .position(|grain| grain.is_some_and(|it| it.matter != Matter::Grass));
            let Some(oldest) = oldest else {
                continue;
            };
            column.grains[oldest] = None;
            column.grains[oldest..].rotate_left(1);
            self.count -= 1;
            self.disturbed.push_back(cell);
            return;
        }
    }

    /// Takes away the grain that is seen in `cell`. What lies around it may slide after it:
    /// ask [`Lying::next_disturbed`].
    pub fn lift(&mut self, cell: IVec2) -> Option<Grain> {
        let top = self.column(cell).height().checked_sub(1)?;
        let column = self.column_mut(cell);
        let grain = column.grains[top].take();
        if grain.is_some_and(|it| it.matter == Matter::Grass) {
            self.grass -= 1;
        } else {
            column.left += 1;
        }
        self.count -= 1;
        self.disturbed.push_back(cell);
        if self.oldest_first.len() > self.count + MOST_LEFT {
            self.forget_left();
        }
        grain
    }

    fn forget_left(&mut self) {
        let Self {
            chunks,
            oldest_first,
            ..
        } = self;
        oldest_first.retain(|cell| {
            let (chunk, index) = place(*cell);
            let Some(columns) = chunks.get_mut(&chunk) else {
                return false;
            };
            let left = &mut columns[index].left;
            let is_there = *left == 0;
            *left = left.saturating_sub(1);
            is_there
        });
    }

    /// How many times [`Lying::next_disturbed`] has an answer.
    pub fn disturbed(&self) -> usize {
        self.disturbed.len()
    }

    /// A cell that has lost a grain since it was last returned here.
    pub fn next_disturbed(&mut self) -> Option<IVec2> {
        self.disturbed.pop_front()
    }

    /// Where the top of `cell` slides to, if it is too steep to hold. What lies already holds
    /// steeper than what is laid down by [`Lying::rest`].
    pub fn slide_from(&self, cell: IVec2, level: &Level) -> Option<IVec2> {
        let column = self.column(cell);
        let steepest = column.top()?.matter.traits().steepest;
        let holds = steepest + STEEPER_ONCE_PACKED;
        let most_below = column.height().checked_sub(holds + 1)?;
        AROUND
            .into_iter()
            .map(|step| cell + step)
            .map(|to| (self.column(to).height(), to))
            .filter(|(height, to)| *height <= most_below && is_inside(*to, level))
            .min_by_key(|(height, _)| *height)
            .map(|(_, to)| to)
    }

    /// The water joined to the cells in `from` that are wet, across narrow gaps too, as far as
    /// `goes_on` allows. Nearest first, each cell with the number of steps the water was
    /// followed to it, none for a cell of `from`. A step leads at most [`WIDEST_GAP`] cells on in
    /// each direction.
    pub fn water_joined_to(
        &self,
        from: impl IntoIterator<Item = IVec2>,
        goes_on: impl Fn(IVec2) -> bool,
    ) -> Vec<(IVec2, usize)> {
        let is_open = |cell: IVec2| self.column(cell).is_wet() && goes_on(cell);
        let mut seen: HashSet<IVec2> = HashSet::default();
        let mut joined: Vec<_> = from
            .into_iter()
            .filter(|cell| is_open(*cell) && seen.insert(*cell))
            .map(|cell| (cell, 0))
            .collect();
        let mut followed = 0;
        while let Some(&(cell, steps)) = joined.get(followed) {
            followed += 1;
            for y in -WIDEST_GAP..=WIDEST_GAP {
                for x in -WIDEST_GAP..=WIDEST_GAP {
                    let near = cell + IVec2::new(x, y);
                    if !seen.contains(&near) && is_open(near) {
                        seen.insert(near);
                        joined.push((near, steps + 1));
                    }
                }
            }
        }
        joined
    }

    pub fn clear(&mut self) {
        self.chunks.clear();
        self.changed = Changes::Everywhere;
        self.oldest_first.clear();
        self.count = 0;
        self.grass = 0;
        self.disturbed.clear();
    }

    fn put(&mut self, grain: Grain, cell: IVec2) {
        let grains = &mut self.column_mut(cell).grains;
        if let Some(free) = grains.iter().position(Option::is_none) {
            let stays_on_top = |it: &Option<Grain>| {
                it.is_some_and(|it| matches!(it.matter, Matter::Water | Matter::Ice))
            };
            let sinks_to = match grains.iter().position(stays_on_top) {
                Some(surface) if grain.matter != Matter::Water => surface,
                _ => free,
            };
            grains[free] = Some(grain);
            grains[sinks_to..=free].rotate_right(1);
            self.count += 1;
            if grain.matter == Matter::Grass {
                self.grass += 1;
            } else {
                self.oldest_first.push_back(cell);
            }
        }
    }

    fn column_mut(&mut self, cell: IVec2) -> &mut Column {
        let (chunk, index) = place(cell);
        self.changed.add(cell);
        let columns = self
            .chunks
            .entry(chunk)
            .or_insert_with(|| vec![Column::default(); (CHUNK * CHUNK) as usize].into());
        &mut columns[index]
    }
}

pub fn cell_at(at: Vec2) -> IVec2 {
    (at / CELL).floor().as_ivec2()
}

pub fn centre_of(cell: IVec2) -> Vec2 {
    (cell.as_vec2() + 0.5) * CELL
}

/// The cells whose centres are less than `reach` from `centre`, and where they are from it.
pub fn cells_within(centre: Vec2, reach: f32) -> impl Iterator<Item = (IVec2, Vec2)> {
    let first = cell_at(centre - reach);
    let last = cell_at(centre + reach);
    (first.y..=last.y)
        .flat_map(move |y| (first.x..=last.x).map(move |x| IVec2::new(x, y)))
        .map(move |cell| (cell, centre_of(cell) - centre))
        .filter(move |(_, off)| off.length_squared() < reach * reach)
}

/// How far `at` is from the straight way between two places.
pub fn distance_to_way(at: Vec2, from: Vec2, to: Vec2) -> f32 {
    let way = to - from;
    let part = (at - from).dot(way) / way.length_squared().max(f32::EPSILON);
    at.distance(from + way * part.clamp(0.0, 1.0))
}

/// The cells whose centres are less than `radius` from the straight way between two places.
pub fn cells_along(from: Vec2, to: Vec2, radius: f32) -> impl Iterator<Item = IVec2> {
    cells_within(from.midpoint(to), from.distance(to) / 2.0 + radius)
        .map(|(cell, _)| cell)
        .filter(move |cell| distance_to_way(centre_of(*cell), from, to) < radius)
}

fn is_inside(cell: IVec2, level: &Level) -> bool {
    level.has_room(centre_of(cell), 0.0)
}

fn place(cell: IVec2) -> (IVec2, usize) {
    let within = cell.rem_euclid(IVec2::splat(CHUNK));
    (
        cell.div_euclid(IVec2::splat(CHUNK)),
        (within.y * CHUNK + within.x) as usize,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grain(matter: Matter) -> Grain {
        Grain { matter, shade: 0 }
    }

    fn poured(matter: Matter, count: usize, at: Vec2) -> Lying {
        let mut lying = Lying::default();
        for _ in 0..count {
            lying.rest(grain(matter), at, Vec2::X, &Level::default());
        }
        lying
    }

    #[test]
    fn grains_poured_on_one_spot_spread_to_a_heap() {
        let at = Vec2::new(-51.0, 33.0);
        for matter in Matter::ALL {
            let lying = poured(matter, 800, at);
            assert_eq!(lying.count(), 800);
            let farthest = lying
                .cells()
                .map(|cell| centre_of(cell).distance(at))
                .fold(0.0, f32::max);
            assert!((12.0..80.0).contains(&farthest), "{matter:?} {farthest}");
            for cell in lying.cells() {
                for step in AROUND {
                    let height = lying.column(cell).height();
                    let below = lying.column(cell + step).height();
                    assert!(height <= below + matter.traits().steepest);
                }
            }
        }
    }

    #[test]
    fn a_heap_at_the_edge_stays_inside() {
        let corner = Level::default().clamp(Vec2::splat(1e6), 0.0);
        let lying = poured(Matter::Earth, 800, corner - 1.0);
        assert_eq!(lying.count(), 800);
        assert!(lying.cells().all(|cell| is_inside(cell, &Level::default())));
    }

    #[test]
    fn the_grain_that_came_last_is_seen_and_the_first_goes_first() {
        let at = Vec2::ZERO;
        let mut lying = poured(Matter::Blood, 9, at);
        let chip = lying
            .rest(grain(Matter::Chip), at, Vec2::X, &Level::default())
            .unwrap();
        assert_eq!(lying.column(chip).top(), Some(grain(Matter::Chip)));
        for left in (1..=9).rev() {
            lying.remove_oldest();
            assert_eq!(lying.count(), left);
            assert_eq!(lying.column(chip).top(), Some(grain(Matter::Chip)));
        }
        lying.remove_oldest();
        assert_eq!(lying.column(chip).height(), 0);
    }

    #[test]
    fn whatever_falls_into_water_sinks_beneath_it() {
        let cell = IVec2::ZERO;
        for matter in Matter::ALL {
            let mut lying = Lying::default();
            for laid in [Matter::Earth, Matter::Water, Matter::Water, matter] {
                lying.grow(grain(laid), cell);
            }
            assert!(lying.column(cell).is_wet(), "{matter:?}");
            lying.lift(cell);
            lying.lift(cell);
            assert_eq!(lying.column(cell).is_wet(), matter == Matter::Water);
            let left = if matter == Matter::Water {
                [Some(Matter::Water), Some(Matter::Earth)]
            } else {
                [Some(matter), Some(Matter::Earth)]
            };
            let lifted = [(); 2].map(|()| lying.lift(cell).map(|it| it.matter));
            assert_eq!(lifted, left);
            assert_eq!(lying.count(), 0);
        }
    }
}
