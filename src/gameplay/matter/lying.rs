//! Matter at rest: grains stacked in columns on a grid of cells, kept by place, so that
//! only places where something lies take memory.

use std::collections::VecDeque;

use bevy::{platform::collections::HashMap, prelude::*};

use super::{Grain, Matter};
use crate::gameplay::arena::Level;

/// The width of a cell, which holds one grain beside the next.
pub const CELL: f32 = 2.0;
/// How many cells a chunk has along each side.
pub const CHUNK: i32 = 64;

const HIGHEST: usize = 7;
const MOST_CHANGES: usize = 20_000;
const MOST_ROLLS: usize = 96;
const WIDEST_HEAP: i32 = 40;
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

/// The grains of one cell, from the ground up. The lowest has lain there longest.
#[derive(Clone, Copy, Default)]
pub struct Column {
    grains: [Option<Grain>; HIGHEST],
}

impl Column {
    pub fn height(&self) -> usize {
        self.grains.iter().flatten().count()
    }

    pub fn top(&self) -> Option<Grain> {
        self.grains.iter().flatten().last().copied()
    }
}

impl Lying {
    pub fn count(&self) -> usize {
        self.oldest_first.len()
    }

    #[cfg(test)]
    pub fn cells(&self) -> impl Iterator<Item = IVec2> {
        self.oldest_first.iter().copied()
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

    /// Lays `grain` down at `at`, or where it rolls from there because the place is
    /// taken: downhill, towards `heading` where it is equally steep, and off the top of a
    /// heap that is as high as can be. Returns the cell it
    /// came to lie in, or `None` if there was room nowhere near.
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

    pub fn turn_to_ash(&mut self, cell: IVec2) {
        let ember = self
            .column_mut(cell)
            .grains
            .iter_mut()
            .flatten()
            .find(|grain| grain.matter == Matter::Ember);
        if let Some(ember) = ember {
            ember.matter = Matter::Ash;
        }
    }

    pub fn remove_oldest(&mut self) {
        if let Some(cell) = self.oldest_first.pop_front() {
            let grains = &mut self.column_mut(cell).grains;
            grains[0] = None;
            grains.rotate_left(1);
        }
    }

    pub fn clear(&mut self) {
        self.chunks.clear();
        self.changed = Changes::Everywhere;
        self.oldest_first.clear();
    }

    fn put(&mut self, grain: Grain, cell: IVec2) {
        let free = self
            .column_mut(cell)
            .grains
            .iter_mut()
            .find(|place| place.is_none());
        if let Some(free) = free {
            *free = Some(grain);
            self.oldest_first.push_back(cell);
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
}
