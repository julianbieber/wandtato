//! How water on the ground turns to ice, and ice by itself to water again.

use bevy::prelude::*;

use super::{
    Grains, Matter,
    lying::{cells_along, centre_of, distance_to_way},
};

pub const LASTS: f32 = 6.0;
const UNEVEN: f32 = 0.25;
const RUNS_ON_FOR: f32 = 110.0;

impl Grains {
    pub(super) fn freeze(&mut self, from: Vec2, to: Vec2, radius: f32) {
        let puddle = self
            .lying
            .water_joined_to(cells_along(from, to, radius), |cell| {
                distance_to_way(centre_of(cell), from, to) <= RUNS_ON_FOR
            });
        for (cell, _) in puddle {
            self.lying.turn(cell, Matter::Water, Matter::Ice);
            let lasts = LASTS * self.dice.between(1.0 - UNEVEN, 1.0);
            self.frozen.insert(cell, lasts);
            self.just_frozen.insert(cell);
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
