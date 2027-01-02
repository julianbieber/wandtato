//! How far light gets from where it starts before a wall stops it, in every direction, in
//! the form `light.wesl` reads.

use std::f32::consts::TAU;

use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::gameplay::arena::Level;

/// Where a shader finds the reaches of everything that shines or sees.
pub const REACHES: Handle<Image> = uuid_handle!("5d0c6f0e-6f0b-4c0e-9a55-3b1f6f2f7c11");

/// How many rays there is space for, those of all sources together.
pub const SPACE: usize = (ACROSS * DOWN) as usize;

const ACROSS: u32 = 2048;
const DOWN: u32 = 40;
const UNSTOPPED: f32 = 1e6;

/// The rays of one source among all that were cast. None if no wall is near enough to
/// stop any.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Fan {
    pub first: usize,
    pub rays: usize,
}

/// The lengths of all rays that were cast.
#[derive(Default)]
pub struct Reaches(Vec<f32>);

impl Reaches {
    /// Sends `rays` rays from `from` as far as `radius`, evenly around and counterclockwise
    /// from the right. Rays beyond [`SPACE`] are lost, and what they would have lit is lit
    /// as if there were no walls.
    pub fn cast(&mut self, level: &Level, from: Vec2, radius: f32, rays: usize) -> Fan {
        if level.wall_clearance(from) >= radius {
            return Fan::default();
        }
        let first = self.0.len();
        self.0.extend((0..rays).map(|ray| {
            let direction = Vec2::from_angle(ray as f32 / rays as f32 * TAU);
            level
                .light_end(from, direction, radius)
                .unwrap_or(UNSTOPPED)
        }));
        Fan { first, rays }
    }

    pub fn picture(mut self) -> Image {
        self.0.resize(SPACE, UNSTOPPED);
        Image::new(
            Extent3d {
                width: ACROSS,
                height: DOWN,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            self.0.into_iter().flat_map(f32::to_le_bytes).collect(),
            TextureFormat::R32Float,
            RenderAssetUsages::RENDER_WORLD,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RAYS: usize = 360;
    const RIGHT: usize = 0;
    const LEFT: usize = 180;

    fn cast(level: &Level, from: Vec2, radius: f32) -> Vec<f32> {
        let mut reaches = Reaches::default();
        let fan = reaches.cast(level, from, radius, RAYS);
        reaches.0[fan.first..][..fan.rays].to_vec()
    }

    #[test]
    fn a_wall_stops_the_rays_towards_it_and_no_others() {
        let level = Level::with_a_wall_from_100_to_160_open_around_y_250();
        let reaches = cast(&level, Vec2::ZERO, 400.0);
        assert!((100.0..130.0).contains(&reaches[RIGHT]));
        assert_eq!(reaches[LEFT], UNSTOPPED);
    }

    #[test]
    fn rays_get_through_an_opening() {
        let level = Level::with_a_wall_from_100_to_160_open_around_y_250();
        let reaches = cast(&level, Vec2::new(0.0, 250.0), 400.0);
        assert_eq!(reaches[RIGHT], UNSTOPPED);
        assert!(reaches[45] < 200.0);
    }

    #[test]
    fn what_is_far_from_every_wall_needs_no_rays() {
        assert!(cast(&Level::default(), Vec2::ZERO, 400.0).is_empty());
    }

    #[test]
    fn every_source_has_rays_of_its_own() {
        let level = Level::with_a_wall_from_100_to_160_open_around_y_250();
        let mut reaches = Reaches::default();
        let fans = [100, 50].map(|rays| reaches.cast(&level, Vec2::ZERO, 400.0, rays));
        assert_eq!(
            fans[0],
            Fan {
                first: 0,
                rays: 100
            }
        );
        assert_eq!(
            fans[1],
            Fan {
                first: 100,
                rays: 50
            }
        );
    }
}
