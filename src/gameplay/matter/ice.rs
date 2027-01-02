//! How water on the ground turns to ice, and ice to water again.

use bevy::prelude::*;

use super::{
    Grains, Matter,
    lying::{cells_within, centre_of},
};

pub const LASTS: f32 = 6.0;
const UNEVEN: f32 = 0.25;
const RUNS_ON_FOR: f32 = 110.0;
const WIDEST_GAP: i32 = 2;

impl Grains {
    pub(super) fn freeze(&mut self, from: Vec2, to: Vec2, radius: f32) {
        let away_from_way = |at: Vec2| {
            let way = to - from;
            let part = (at - from).dot(way) / way.length_squared().max(f32::EPSILON);
            at.distance(from + way * part.clamp(0.0, 1.0))
        };
        let mut reached: Vec<IVec2> =
            cells_within(from.midpoint(to), from.distance(to) / 2.0 + radius)
                .map(|(cell, _)| cell)
                .filter(|cell| away_from_way(centre_of(*cell)) < radius)
                .collect();
        while let Some(cell) = reached.pop() {
            if !self.lying.column(cell).is_wet() || away_from_way(centre_of(cell)) > RUNS_ON_FOR {
                continue;
            }
            self.lying.turn(cell, Matter::Water, Matter::Ice);
            let lasts = LASTS * self.dice.between(1.0 - UNEVEN, 1.0);
            self.frozen.insert(cell, lasts);
            self.just_frozen.insert(cell);
            let near = -WIDEST_GAP..=WIDEST_GAP;
            reached.extend(
                near.clone()
                    .flat_map(|y| near.clone().map(move |x| cell + IVec2::new(x, y))),
            );
        }
    }

    pub(super) fn thaw(&mut self, seconds: f32) {
        let Self { frozen, lying, .. } = self;
        frozen.retain(|cell, left| {
            *left -= seconds;
            if *left <= 0.0 {
                lying.turn(*cell, Matter::Ice, Matter::Water);
            }
            *left > 0.0
        });
    }
}
