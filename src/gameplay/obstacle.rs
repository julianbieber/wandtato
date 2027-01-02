//! What stands in the rooms of a level and is in the way: where it stands, how much room it
//! takes, and what it looks like.

use std::{f32::consts::TAU, iter, ops::Range};

use bevy::{
    asset::{AssetPath, RenderAssetUsages, embedded_asset, embedded_path, load_embedded_asset},
    image::ImageLoaderSettings,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
    sprite_render::{AlphaMode2d, Material2d},
};

use super::{
    Phase,
    arena::Level,
    levels::open_level,
    light::{Lights, LitMaterial, REACHES, lit_material},
    maze::Dice,
};
use crate::screens::Screen;

const PAIRS: usize = 4;
const ATTEMPTS: usize = 2000;
const COVER_WITHIN: f32 = 480.0;
const PASSAGE: f32 = 100.0;
const OTHER_DICE: u64 = 0x6f62_7374_6163_6c65;

const PICTURES: usize = 3;
const ABOVE_LYING_MATTER: f32 = -5.0;

/// Shows the obstacles of every wave. Needs a renderer and [`LightPlugin`].
///
/// [`LightPlugin`]: super::light::LightPlugin
pub struct ObstaclePlugin;

impl Plugin for ObstaclePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "obstacle/obstacle.wesl");
        embedded_asset!(app, "obstacle/colors.png");
        embedded_asset!(app, "obstacle/slopes.png");
        app.add_plugins((lit_material::<Surface>, show));
    }
}

fn show(app: &mut App) {
    app.init_resource::<Pictures>()
        .add_systems(OnEnter(Phase::Fighting), show_obstacles.after(open_level));
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Rock,
    DeadTree,
}

impl Kind {
    fn radii(self) -> Range<f32> {
        match self {
            Kind::Rock => 28.0..46.0,
            Kind::DeadTree => 14.0..18.0,
        }
    }

    fn picture_reach(self) -> f32 {
        match self {
            Kind::Rock => 1.25,
            Kind::DeadTree => 4.0,
        }
    }
}

/// Something round that stops bodies and everything that flies.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Obstacle {
    pub kind: Kind,
    pub at: Vec2,
    /// How far from its middle it stops things.
    pub radius: f32,
}

impl Obstacle {
    /// How far `at` is from its edge. Negative inside it.
    pub fn clearance(&self, at: Vec2) -> f32 {
        self.at.distance(at) - self.radius
    }

    /// The nearest place to `at` where a body of `radius` touches it from outside.
    pub fn push_out(&self, at: Vec2, radius: f32) -> Vec2 {
        self.at + (at - self.at).normalize_or(Vec2::X) * (self.radius + radius)
    }
}

/// The obstacles that belong to `seed` on ground of `size` around the origin, where
/// `clearance` tells how far a place is from the nearest wall. The largest body gets
/// around each of them on every side and has room at the origin and at the `kept_free`
/// places. Where that leaves little space there are fewer of them, or none.
pub fn scatter(
    seed: u64,
    size: Vec2,
    kept_free: &[Vec2],
    clearance: impl Fn(Vec2) -> f32,
) -> Vec<Obstacle> {
    let mut dice = Dice(seed ^ OTHER_DICE);
    let mut placed: Vec<Obstacle> = Vec::new();
    let everywhere = size / 2.0;
    let near = Vec2::splat(COVER_WITHIN);
    for reach in iter::once(near).chain(iter::repeat_n(everywhere, PAIRS - 1)) {
        for kind in [Kind::Rock, Kind::DeadTree] {
            let fits = |drawn: &Obstacle| {
                let leaves_room_at = |at: &Vec2| drawn.clearance(*at) >= PASSAGE;
                let mut others = placed.iter();
                clearance(drawn.at) >= drawn.radius + PASSAGE
                    && leaves_room_at(&Vec2::ZERO)
                    && kept_free.iter().all(leaves_room_at)
                    && others.all(|other| drawn.clearance(other.at) >= other.radius + PASSAGE)
            };
            let mut find = |reach| {
                iter::repeat_with(|| draw(&mut dice, kind, reach))
                    .take(ATTEMPTS)
                    .find(fits)
            };
            let found = find(reach).or_else(|| find(everywhere));
            placed.extend(found);
        }
    }
    placed
}

fn draw(dice: &mut Dice, kind: Kind, reach: Vec2) -> Obstacle {
    Obstacle {
        kind,
        radius: dice.between(kind.radii()),
        at: Vec2::new(
            dice.between(-reach.x..reach.x),
            dice.between(-reach.y..reach.y),
        ),
    }
}

#[derive(Resource)]
struct Pictures {
    colors: Handle<Image>,
    slopes: Handle<Image>,
}

impl FromWorld for Pictures {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        Self {
            colors: load_embedded_asset!(assets, "obstacle/colors.png"),
            slopes: load_embedded_asset!(
                assets,
                "obstacle/slopes.png",
                |settings: &mut ImageLoaderSettings| settings.is_srgb = false
            ),
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Surface {
    #[uniform(0)]
    lights: Lights,
    #[texture(10, sample_type = "float", filterable = false)]
    reaches: Handle<Image>,
    #[texture(1)]
    #[sampler(2)]
    colors: Handle<Image>,
    #[texture(3)]
    #[sampler(4)]
    slopes: Handle<Image>,
}

impl LitMaterial for Surface {
    fn lights(&mut self) -> &mut Lights {
        &mut self.lights
    }
}

impl Material2d for Surface {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("obstacle/obstacle.wesl"))
                .with_source("embedded"),
        )
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

#[derive(Component)]
struct Shown;

fn show_obstacles(
    level: Res<Level>,
    pictures: Res<Pictures>,
    shown: Query<Entity, With<Shown>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut surfaces: ResMut<Assets<Surface>>,
    mut commands: Commands,
) {
    for before in &shown {
        commands.entity(before).despawn();
    }
    if level.obstacles().is_empty() {
        return;
    }
    commands.spawn((
        DespawnOnExit(Screen::Gameplay),
        Shown,
        Mesh2d(meshes.add(mesh_of(level.obstacles()))),
        MeshMaterial2d(surfaces.add(Surface {
            lights: Lights::default(),
            reaches: REACHES,
            colors: pictures.colors.clone(),
            slopes: pictures.slopes.clone(),
        })),
        Transform::from_xyz(0.0, 0.0, ABOVE_LYING_MATTER),
    ));
}

fn mesh_of(obstacles: &[Obstacle]) -> Mesh {
    let mut places = Vec::new();
    let mut in_picture = Vec::new();
    let mut turns = Vec::new();
    let mut corners = Vec::new();
    for obstacle in obstacles {
        let mut dice = Dice(u64::from(obstacle.radius.to_bits()));
        let turn = Vec2::from_angle(dice.between(0.0..TAU));
        let column = dice.between(0.0..PICTURES as f32).floor();
        let row = f32::from(u8::from(obstacle.kind == Kind::DeadTree));
        let reach = obstacle.radius * obstacle.kind.picture_reach();
        let first = places.len() as u32;
        for corner in [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y] {
            let aside = (corner * 2.0 - 1.0) * Vec2::new(1.0, -1.0) * reach;
            places.push((obstacle.at + turn.rotate(aside)).extend(0.0));
            in_picture.push((corner + Vec2::new(column, row)) / Vec2::new(PICTURES as f32, 2.0));
            turns.push(turn.extend(0.0).extend(1.0));
        }
        corners.extend([0, 3, 2, 0, 2, 1].map(|corner| first + corner));
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, places)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, in_picture)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, turns)
    .with_inserted_indices(Indices::U32(corners))
}

#[cfg(test)]
mod tests {
    use bevy::asset::AssetPlugin;

    use super::*;
    use crate::gameplay::{
        arena::ARENA_SIZE,
        maze::WIDEST_BODY,
        testing::{playing, run_frames},
    };

    fn levels() -> impl Iterator<Item = (u64, Level)> {
        (0..40).map(|seed| (seed, Level::maze(seed, 6 + seed as usize % 19)))
    }

    #[test]
    fn every_level_has_a_handful_of_rocks_and_of_dead_trees() {
        for (seed, level) in levels() {
            for kind in [Kind::Rock, Kind::DeadTree] {
                let obstacles = level.obstacles().iter();
                let some = obstacles.filter(|obstacle| obstacle.kind == kind).count();
                assert_eq!(some, PAIRS, "{kind:?} with seed {seed}");
            }
        }
    }

    #[test]
    fn the_same_seed_puts_them_in_the_same_places_and_another_elsewhere() {
        let [a, again, b] = [1, 1, 2].map(|seed| Level::maze(seed, 12).obstacles().to_vec());
        assert_eq!(a, again);
        assert_ne!(a, b);
    }

    #[test]
    fn the_largest_body_gets_all_the_way_around_every_one_of_them() {
        for (seed, level) in levels() {
            for obstacle in level.obstacles() {
                for turn in 0..64 {
                    let aside = Vec2::from_angle(turn as f32 / 64.0 * TAU);
                    for beside in [WIDEST_BODY, 48.0, 70.0] {
                        let at = obstacle.at + aside * (obstacle.radius + beside);
                        assert!(level.has_room(at, WIDEST_BODY), "seed {seed}: {at}");
                    }
                }
            }
        }
    }

    #[test]
    fn they_leave_room_at_the_start_and_where_gold_is_piled_up() {
        for (seed, level) in levels() {
            let deepest = level.rooms().iter().map(|room| room.deepest);
            for at in deepest.chain([Vec2::ZERO]) {
                for obstacle in level.obstacles() {
                    assert!(obstacle.clearance(at) >= PASSAGE, "seed {seed}: {at}");
                }
            }
        }
    }

    #[test]
    fn a_body_pushed_out_of_one_is_not_pushed_into_a_wall() {
        for (seed, level) in levels() {
            for obstacle in level.obstacles() {
                for turn in 0..16 {
                    let inside = obstacle.at + Vec2::from_angle(turn as f32) * 5.0;
                    let at = level.clamp(inside, WIDEST_BODY);
                    assert!(level.has_room(at, WIDEST_BODY), "seed {seed}: {at}");
                }
            }
        }
    }

    #[test]
    fn a_narrow_place_gets_none() {
        assert!(scatter(1, ARENA_SIZE, &[], |_| PASSAGE).is_empty());
    }

    #[test]
    fn every_wave_shows_its_own_and_no_others() {
        let mut app = playing((
            AssetPlugin::default(),
            |app: &mut App| {
                app.init_asset::<Image>()
                    .init_asset::<Mesh>()
                    .init_asset::<Surface>();
            },
            show,
        ));
        for seed in 1..3 {
            let level = Level::maze(seed, 6);
            let expected = mesh_of(level.obstacles());
            app.insert_resource(level);
            for phase in [Phase::Break, Phase::Fighting] {
                app.world_mut()
                    .resource_mut::<NextState<Phase>>()
                    .set(phase);
                run_frames(&mut app, 1);
            }
            let shown = app
                .world_mut()
                .query_filtered::<&Mesh2d, With<Shown>>()
                .single(app.world())
                .unwrap()
                .0
                .clone();
            let meshes = app.world().resource::<Assets<Mesh>>();
            let places = |mesh: &Mesh| {
                let places = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap();
                places.as_float3().unwrap().to_vec()
            };
            assert_eq!(places(meshes.get(&shown).unwrap()), places(&expected));
        }
    }
}
