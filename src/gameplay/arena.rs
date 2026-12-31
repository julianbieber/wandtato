//! The bounded field a run is played on, and the land it is made of.

use std::f32::consts::{SQRT_2, TAU};

use bevy::{
    asset::{AssetPath, RenderAssetUsages, embedded_asset, embedded_path},
    image::ImageSampler,
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
    sprite_render::Material2d,
    time::Real,
};

use super::light::{Lights, LitMaterial, lit_material};
use crate::screens::Screen;

/// Width and height of the arena, which is centred on the world origin.
pub const ARENA_SIZE: Vec2 = Vec2::new(1200.0, 640.0);

const GROUND_Z: f32 = -10.0;
const TEXEL: f32 = 2.0;
const STEEPEST: f32 = 2.0;

const BANK_WIDTH: f32 = 22.0;
const BANK_HEIGHT: f32 = 26.0;
const CREST: f32 = 34.0;
const ABYSS: f32 = 72.0;

const EARTH: Srgba = Srgba::rgb(0.29, 0.23, 0.18);
const LOAM: Srgba = Srgba::rgb(0.37, 0.31, 0.25);
const DEAD_GRASS: Srgba = Srgba::rgb(0.42, 0.39, 0.25);
const STONE: Srgba = Srgba::rgb(0.41, 0.41, 0.42);
const BANK: Srgba = Srgba::rgb(0.52, 0.47, 0.42);

/// Lays the ground of a run. Needs a renderer and [`LightPlugin`].
///
/// [`LightPlugin`]: super::light::LightPlugin
pub struct ArenaPlugin;

impl Plugin for ArenaPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "ground.wesl");
        app.add_plugins((lit_material::<Ground>, lay_ground));
    }
}

/// The point nearest to `position` at which a body of `radius` is wholly inside the
/// arena.
pub fn clamp_to_arena(position: Vec2, radius: f32) -> Vec2 {
    let limit = ARENA_SIZE / 2.0 - Vec2::splat(radius);
    position.clamp(-limit, limit)
}

fn lay_ground(app: &mut App) {
    app.add_systems(OnEnter(Screen::Gameplay), spawn_ground);
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Ground {
    #[uniform(0)]
    lights: Lights,
    #[texture(1)]
    #[sampler(2)]
    slopes: Handle<Image>,
    #[texture(3)]
    #[sampler(4)]
    colors: Handle<Image>,
}

impl LitMaterial for Ground {
    fn lights(&mut self) -> &mut Lights {
        &mut self.lights
    }
}

impl Material2d for Ground {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("ground.wesl")).with_source("embedded"),
        )
    }
}

fn spawn_ground(
    time: Res<Time<Real>>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Ground>>,
    mut commands: Commands,
) {
    let (slopes, colors) = Land::new(time.elapsed().as_nanos() as u32).draw();
    commands.spawn((
        DespawnOnExit(Screen::Gameplay),
        Mesh2d(meshes.add(Rectangle::from_size(ARENA_SIZE + 2.0 * ABYSS))),
        MeshMaterial2d(materials.add(Ground {
            lights: Lights::default(),
            slopes: images.add(slopes),
            colors: images.add(colors),
        })),
        Transform::from_xyz(0.0, 0.0, GROUND_Z),
    ));
}

struct Land {
    seed: u32,
}

impl Land {
    fn new(seed: u32) -> Self {
        Self { seed }
    }

    fn draw(&self) -> (Image, Image) {
        let size = ((ARENA_SIZE + 2.0 * ABYSS) / TEXEL).as_uvec2();
        let corner = Vec2::new(-1.0, 1.0) * (ARENA_SIZE / 2.0 + ABYSS);
        let at = |x: u32, y: u32| corner + Vec2::new(x as f32 + 0.5, -(y as f32 + 0.5)) * TEXEL;

        let stride = size.x as usize + 1;
        let heights: Vec<f32> = (0..=size.y)
            .flat_map(|y| (0..=size.x).map(move |x| (x, y)))
            .map(|(x, y)| self.height(at(x, y)))
            .collect();

        let mut slopes = Vec::new();
        let mut colors = Vec::new();
        for y in 0..size.y {
            for x in 0..size.x {
                let here = y as usize * stride + x as usize;
                let east = (heights[here + 1] - heights[here]) / TEXEL;
                let north = (heights[here] - heights[here + stride]) / TEXEL;
                slopes.extend([slope_to_byte(east), slope_to_byte(north), 0, u8::MAX]);
                colors.extend(self.color(at(x, y)).to_u8_array());
            }
        }
        (
            picture(size, slopes, TextureFormat::Rgba8Unorm),
            picture(size, colors, TextureFormat::Rgba8UnormSrgb),
        )
    }

    fn height(&self, at: Vec2) -> f32 {
        let swells = 15.0 * self.noise(0, at / 230.0) + 15.0 * self.noise(1, at / 88.0);
        let bumps = 5.5 * self.noise(2, at / 37.0) + 1.3 * self.noise(3, at / 14.0);
        let stone = self.stone(at);
        let slabs = if stone > 0.0 {
            3.5 * smoothstep(0.0, 0.16, self.cracks(at)) + 1.5
        } else {
            0.0
        };
        let bank = self.bank(at);
        swells + bumps * (1.0 - 0.6 * stone) + stone * slabs + bank
    }

    fn color(&self, at: Vec2) -> Srgba {
        let patches = self.noise(10, at / 120.0) + 0.5 * self.noise(11, at / 35.0);
        let mut color = EARTH.mix(&LOAM, smoothstep(-0.5, 0.5, patches));

        let tufts = self.noise(12, at * Vec2::new(0.22, 0.07));
        let meadow = self.noise(13, at / 140.0) + 0.4 * self.noise(14, at / 28.0);
        let grass = smoothstep(0.1, 0.4, meadow) * (0.55 + 0.45 * tufts);
        color = color.mix(&DEAD_GRASS, grass.clamp(0.0, 1.0));

        let stone = self.stone(at);
        if stone > 0.0 {
            let crack = smoothstep(0.0, 0.12, self.cracks(at));
            color = color.mix(&(STONE * (0.45 + 0.55 * crack)), stone);
        }

        let outside = outside_arena(at);
        let bank = smoothstep(0.0, 8.0, outside);
        color = color.mix(&BANK, bank);
        let foot = 1.0 - 0.6 * smoothstep(7.0, 0.0, outside.abs());
        let fall = smoothstep(
            ABYSS - 4.0,
            CREST,
            outside + 9.0 * self.noise(15, at / 22.0),
        );
        let speckle = 1.0 + 0.12 * self.noise(16, at / 5.0);
        (color * (foot * fall * speckle)).with_alpha(1.0)
    }

    fn stone(&self, at: Vec2) -> f32 {
        let outcrop = self.noise(4, at / 170.0) + 0.35 * self.noise(5, at / 45.0);
        smoothstep(0.3, 0.42, outcrop)
    }

    fn bank(&self, at: Vec2) -> f32 {
        let outside = outside_arena(at);
        let ragged = 1.0 + 0.5 * self.noise(6, at / 45.0) + 0.2 * self.noise(7, at / 17.0);
        BANK_HEIGHT * ragged * smoothstep(0.0, BANK_WIDTH, outside)
            - 60.0 * smoothstep(CREST, ABYSS, outside)
    }

    fn cracks(&self, at: Vec2) -> f32 {
        let healed = 0.7 * self.noise(17, at / 60.0).max(0.0);
        let bend = Vec2::new(self.noise(8, at / 50.0), self.noise(9, at / 50.0));
        let at = at / 44.0 + 0.7 * bend;
        let cell = at.floor().as_ivec2();
        let (mut nearest, mut second) = (f32::MAX, f32::MAX);
        for y in -1..=1 {
            for x in -1..=1 {
                let neighbour = cell + IVec2::new(x, y);
                let bits = self.hash(20, neighbour);
                let jitter =
                    Vec2::new((bits & 0xffff) as f32, (bits >> 16) as f32) / u16::MAX as f32;
                let distance = at.distance(neighbour.as_vec2() + jitter);
                second = second.min(distance.max(nearest));
                nearest = nearest.min(distance);
            }
        }
        second - nearest + healed
    }

    fn noise(&self, layer: u32, at: Vec2) -> f32 {
        let cell = at.floor();
        let inside = at - cell;
        let pull = |x, y| {
            let corner = IVec2::new(x, y);
            let angle = self.hash(layer, cell.as_ivec2() + corner) as f32 / u32::MAX as f32 * TAU;
            Vec2::from_angle(angle).dot(inside - corner.as_vec2())
        };
        let ease = inside * inside * inside * (inside * (inside * 6.0 - 15.0) + 10.0);
        let low = pull(0, 0).lerp(pull(1, 0), ease.x);
        let high = pull(0, 1).lerp(pull(1, 1), ease.x);
        low.lerp(high, ease.y) * SQRT_2
    }

    fn hash(&self, layer: u32, cell: IVec2) -> u32 {
        [layer, cell.x as u32, cell.y as u32]
            .into_iter()
            .fold(scramble(self.seed), |bits, next| {
                scramble(bits ^ next.wrapping_mul(0x9e37_79b9))
            })
    }
}

fn outside_arena(at: Vec2) -> f32 {
    let beyond = at.abs() - ARENA_SIZE / 2.0;
    beyond.max(Vec2::ZERO).length() + beyond.max_element().min(0.0)
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn scramble(bits: u32) -> u32 {
    let bits = (bits ^ (bits >> 16)).wrapping_mul(0x7feb_352d);
    let bits = (bits ^ (bits >> 15)).wrapping_mul(0x846c_a68b);
    bits ^ (bits >> 16)
}

fn slope_to_byte(slope: f32) -> u8 {
    ((slope / STEEPEST * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8
}

fn picture(size: UVec2, bytes: Vec<u8>, format: TextureFormat) -> Image {
    let extent = Extent3d {
        width: size.x,
        height: size.y,
        depth_or_array_layers: 1,
    };
    let mut image = Image::new(
        extent,
        TextureDimension::D2,
        bytes,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

#[cfg(test)]
mod tests {
    use bevy::asset::AssetPlugin;

    use super::*;
    use crate::gameplay::testing::{playing, run_frames};

    fn laid(app: &mut App) -> (Vec<u8>, Vec<u8>) {
        let ground = app
            .world_mut()
            .query::<&MeshMaterial2d<Ground>>()
            .single(app.world())
            .unwrap()
            .0
            .clone();
        let ground = app.world().resource::<Assets<Ground>>().get(&ground);
        let images = app.world().resource::<Assets<Image>>();
        let bytes = |image| images.get(image).unwrap().data.clone().unwrap();
        let ground = ground.unwrap();
        (bytes(&ground.slopes), bytes(&ground.colors))
    }

    fn with_ground() -> App {
        playing((
            AssetPlugin::default(),
            |app: &mut App| {
                app.init_asset::<Image>()
                    .init_asset::<Mesh>()
                    .init_asset::<Ground>();
            },
            lay_ground,
        ))
    }

    fn all_over_the_arena() -> impl Iterator<Item = Vec2> {
        let steps = (ARENA_SIZE / 10.0).as_ivec2() / 2;
        (-steps.y..=steps.y).flat_map(move |y| {
            (-steps.x..=steps.x).map(move |x| Vec2::new(x as f32, y as f32) * 10.0)
        })
    }

    #[test]
    fn a_body_stops_with_its_edge_on_the_wall() {
        assert_eq!(
            clamp_to_arena(Vec2::new(10_000.0, -10_000.0), 10.0),
            Vec2::new(590.0, -310.0)
        );
    }

    #[test]
    fn a_position_inside_is_unchanged() {
        let inside = Vec2::new(12.0, -34.0);
        assert_eq!(clamp_to_arena(inside, 10.0), inside);
    }

    #[test]
    fn another_try_brings_a_different_ground() {
        let mut app = with_ground();
        let first = laid(&mut app);
        run_frames(&mut app, 2);
        assert!(laid(&mut app) == first);

        app.world_mut()
            .resource_mut::<NextState<Screen>>()
            .set(Screen::Gameplay);
        run_frames(&mut app, 1);
        let second = laid(&mut app);
        assert!(second.0 != first.0);
        assert!(second.1 != first.1);
    }

    #[test]
    fn the_land_rises_right_behind_the_line_that_stops_a_body() {
        let edge = ARENA_SIZE / 2.0;
        for seed in 0..20 {
            let land = Land::new(seed);
            for along in -9..=9 {
                let along = along as f32 / 10.0;
                for (foot, out) in [
                    (Vec2::new(edge.x, along * edge.y), Vec2::X),
                    (Vec2::new(along * edge.x, edge.y), Vec2::Y),
                ] {
                    for side in [-1.0, 1.0] {
                        let (foot, out) = (side * foot, side * out);
                        assert_eq!(land.bank(foot), 0.0);
                        let crest = land.bank(foot + out * BANK_WIDTH);
                        assert!(crest > BANK_HEIGHT / 4.0, "{crest} at {foot}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_ground_is_uneven_but_flat_enough_to_draw_its_slopes() {
        for seed in 0..5 {
            let land = Land::new(seed);
            let slopes: Vec<f32> = all_over_the_arena()
                .map(|at| (land.height(at + Vec2::X * TEXEL) - land.height(at)) / TEXEL)
                .collect();
            let steep = |least: f32| {
                let steep = slopes.iter().filter(|slope| slope.abs() > least);
                steep.count() as f32 / slopes.len() as f32
            };
            assert!(steep(0.15) > 0.3, "{}", steep(0.15));
            assert!(steep(STEEPEST) < 0.01, "{}", steep(STEEPEST));
        }
    }

    #[test]
    fn the_ground_is_much_darker_than_gold_everywhere() {
        let gold = Color::srgb(0.85, 0.55, 0.1).luminance();
        for seed in 0..5 {
            let land = Land::new(seed);
            let brightest = all_over_the_arena()
                .map(|at| land.color(at).luminance())
                .fold(0.0, f32::max);
            assert!(brightest < gold / 1.5, "{brightest} against {gold}");
        }
    }
}
