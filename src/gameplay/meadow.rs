//! Where dead grass grows in a level.

use std::{f32::consts::TAU, iter, ops::Range};

use bevy::prelude::*;

use super::maze::Dice;

const MEADOWS: usize = 11;
const RADII: Range<f32> = 50.0..95.0;
const NEAR_THE_START: Vec2 = Vec2::new(420.0, 300.0);
const START: f32 = 60.0;
const ATTEMPTS: usize = 400;
const DENSEST: f32 = 0.62;
const WOBBLE: f32 = 0.3;
const OTHER_DICE: u64 = 0x6d65_6164_6f77_7321;

/// A patch of dead grass with a ragged edge.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Meadow {
    pub at: Vec2,
    /// No grass of it grows farther from its middle than this.
    pub radius: f32,
    phases: Vec3,
}

impl Meadow {
    /// The share of the ground that is covered `off` its middle.
    pub fn density(&self, off: Vec2) -> f32 {
        let angle = off.to_angle();
        let wobble = (2.0 * angle + self.phases.x).sin()
            + (3.0 * angle + self.phases.y).sin()
            + (7.0 * angle + self.phases.z).sin();
        let edge = self.radius * (1.0 - WOBBLE * (0.5 + wobble / 6.0));
        (2.5 * (1.0 - off.length() / edge)).clamp(0.0, 1.0) * DENSEST
    }
}

/// The meadows that belong to `seed` on ground of `size` around the origin, where there is
/// space one of them near the origin, but none at it. `is_open` tells whether a place is
/// free ground. Their edges may reach into what is not.
pub fn sow(seed: u64, size: Vec2, is_open: impl Fn(Vec2) -> bool) -> Vec<Meadow> {
    let mut dice = Dice(seed ^ OTHER_DICE);
    let mut sown: Vec<Meadow> = Vec::new();
    for reach in iter::once(NEAR_THE_START).chain(iter::repeat_n(size / 2.0, MEADOWS - 1)) {
        let found = iter::repeat_with(|| draw(&mut dice, reach))
            .take(ATTEMPTS)
            .find(|drawn| {
                is_open(drawn.at)
                    && drawn.at.length() > drawn.radius + START
                    && sown
                        .iter()
                        .all(|other| other.at.distance(drawn.at) > other.radius + drawn.radius)
            });
        sown.extend(found);
    }
    sown
}

fn draw(dice: &mut Dice, reach: Vec2) -> Meadow {
    Meadow {
        at: Vec2::new(
            dice.between(-reach.x..reach.x),
            dice.between(-reach.y..reach.y),
        ),
        radius: dice.between(RADII),
        phases: Vec3::from_array([(); 3].map(|()| dice.between(0.0..TAU))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Vec2 = Vec2::new(3600.0, 1920.0);

    #[test]
    fn meadows_lie_on_open_ground_apart_from_each_other_and_from_the_start() {
        let is_open = |at: Vec2| at.x > -500.0;
        for seed in 0..50 {
            let sown = sow(seed, SIZE, is_open);
            assert!(sown.len() > MEADOWS / 2);
            assert!(sown[0].at.abs().cmple(NEAR_THE_START).all());
            for (index, meadow) in sown.iter().enumerate() {
                assert!(is_open(meadow.at));
                assert!(meadow.at.length() > meadow.radius);
                for other in &sown[..index] {
                    assert!(other.at.distance(meadow.at) > other.radius + meadow.radius);
                }
            }
        }
    }

    #[test]
    fn a_seed_always_gives_the_same_meadows() {
        assert_eq!(sow(7, SIZE, |_| true), sow(7, SIZE, |_| true));
        assert_ne!(sow(7, SIZE, |_| true), sow(8, SIZE, |_| true));
    }

    #[test]
    fn grass_is_dense_in_the_middle_and_none_grows_beyond_the_radius() {
        for meadow in sow(3, SIZE, |_| true) {
            assert_eq!(meadow.density(Vec2::X), DENSEST);
            for turn in 0..64 {
                let off = Vec2::from_angle(turn as f32 / 64.0 * TAU) * meadow.radius;
                assert_eq!(meadow.density(off), 0.0);
            }
        }
    }
}
