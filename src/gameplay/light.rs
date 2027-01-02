//! Darkness over the arena, and the lights that push it back.
//!
//! Everything drawn in the world lies in the dark unless a [`Light`] reaches it, and walls
//! and obstacles stop light. Whatever is drawn at a height of two or more, and all UI,
//! keeps its own brightness. What walls hide from the player is not seen at all, except
//! what is drawn at a height of three or more, and UI.

mod reach;

use std::f32::consts::TAU;

use bevy::{
    asset::{AssetEventSystems, AssetPath, embedded_asset, embedded_path},
    mesh::MeshVertexBufferLayoutRef,
    prelude::*,
    render::render_resource::{
        AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState,
        RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
    sprite_render::{AlphaMode2d, Material2d, Material2dKey, Material2dPipeline, Material2dPlugin},
};

pub use reach::REACHES;

use super::{Pause, arena::Level, bolt::Bolt, player::Player};
use crate::screens::Screen;
use reach::{Fan, Reaches, SPACE};

const DARKNESS_Z: f32 = 1.5;
const DARKNESS_SIZE: f32 = 20_000.0;
const MAX_LIGHTS: usize = 128;

const SIGHT_Z: f32 = 2.5;
const SIGHT_RADIUS: f32 = 1700.0;
const SIGHT_RAYS: usize = 2048;
const BETWEEN_RAYS: f32 = 4.0;
const MOST_RAYS: usize = (SPACE - SIGHT_RAYS) / MAX_LIGHTS;
const OUT_OF_THE_WAY: f32 = 1.0;

/// What the player carries while unharmed.
pub const LANTERN: Light = Light {
    color: LinearRgba::rgb(1.6, 0.72, 0.1),
    radius: 380.0,
    flicker: 0.25,
};
const BOLT_REACH: f32 = 110.0;

/// Darkens the arena during a run and hides what walls keep from the player's sight. Gives
/// the player a lantern and every bolt a light of its own colour.
pub struct LightPlugin;

impl Plugin for LightPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "light.wesl");
        embedded_asset!(app, "light/sight.wesl");
        app.init_resource::<Lights>()
            .add_plugins((
                lit_material::<Darkness>,
                lit_material::<Sight>,
                hand_out_lights,
                keep_glow_time,
            ))
            .add_systems(OnEnter(Screen::Gameplay), (spawn_darkness, spawn_sight))
            .add_systems(
                PostUpdate,
                gather_lights
                    .in_set(LightSystems)
                    .after(TransformSystems::Propagate)
                    .before(AssetEventSystems)
                    .run_if(in_state(Screen::Gameplay)),
            );
    }
}

#[derive(SystemSet, Clone, PartialEq, Eq, Hash, Debug)]
struct LightSystems;

/// The time by which lights flicker and fog drifts. Stands still while the fight is
/// paused.
#[derive(Resource, Clone, Copy, Default)]
pub struct GlowTime {
    pub seconds: f32,
}

/// Makes [`GlowTime`] available and lets it pass.
pub fn keep_glow_time(app: &mut App) {
    app.init_resource::<GlowTime>()
        .add_systems(Update, pass_time.run_if(not(in_state(Pause::Paused))));
}

fn pass_time(time: Res<Time>, mut glow: ResMut<GlowTime>) {
    glow.seconds += time.delta_secs();
}

/// A material whose shader reads the lights of the arena. Its shader finds them in
/// `light.wesl`, which expects them at binding 0 and [`REACHES`] at binding 10, and is there
/// only with [`LightPlugin`].
pub trait LitMaterial: Material2d {
    fn lights(&mut self) -> &mut Lights;
}

/// Makes `M` available, and keeps the lights of the one entity drawn with it up to
/// date.
pub fn lit_material<M: LitMaterial>(app: &mut App)
where
    M::Data: PartialEq + Eq + std::hash::Hash + Clone,
{
    app.add_plugins(Material2dPlugin::<M>::default())
        .add_systems(
            PostUpdate,
            shine::<M>.after(LightSystems).before(AssetEventSystems),
        );
}

/// Makes its entity shine on the ground and bodies around it, as far as no wall or
/// obstacle is in the way. Follows the entity, also as the child of another, and may change
/// at any time.
///
/// When there are more lights than can be drawn at once, those with the smallest
/// radius stay dark.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
#[require(Transform)]
pub struct Light {
    /// At the centre. A brighter colour is a stronger light, also above one; black is
    /// none at all.
    pub color: LinearRgba,
    /// Where the light has faded to nothing.
    pub radius: f32,
    /// The share of its brightness that comes and goes, from zero for a steady light
    /// to one.
    pub flicker: f32,
}

impl Light {
    pub fn steady(color: impl Into<LinearRgba>, radius: f32) -> Self {
        Self {
            color: color.into(),
            radius,
            flicker: 0.0,
        }
    }
}

fn hand_out_lights(app: &mut App) {
    app.add_observer(light_lantern).add_observer(light_bolt);
}

fn light_lantern(added: On<Add<Player>>, mut commands: Commands) {
    commands.entity(added.entity).insert(LANTERN);
}

fn light_bolt(added: On<Add<Bolt>>, bolts: Query<&Sprite>, mut commands: Commands) {
    if let Ok(sprite) = bolts.get(added.entity) {
        commands
            .entity(added.entity)
            .insert(Light::steady(sprite.color, BOLT_REACH));
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Darkness {
    #[uniform(0)]
    lights: Lights,
    #[texture(10, sample_type = "float", filterable = false)]
    reaches: Handle<Image>,
}

impl LitMaterial for Darkness {
    fn lights(&mut self) -> &mut Lights {
        &mut self.lights
    }
}

/// Every light that is drawn, as a shader reads it. None by default.
#[derive(Resource, ShaderType, Clone)]
pub struct Lights {
    count: UVec4,
    seconds: Vec4,
    sight: Source,
    sources: [Source; MAX_LIGHTS],
}

impl Default for Lights {
    fn default() -> Self {
        gather(&Level::default(), None, [], 0.0).0
    }
}

#[derive(ShaderType, Clone, Copy, Default, PartialEq, Debug)]
struct Source {
    at: Vec4,
    color: Vec4,
}

impl Source {
    fn new(at: Vec2, radius: f32, color: Vec3, fan: Fan) -> Self {
        Self {
            at: at.extend(radius).extend(fan.first as f32),
            color: color.extend(fan.rays as f32),
        }
    }
}

impl Material2d for Darkness {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("light.wesl")).with_source("embedded"),
        )
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }

    fn specialize(
        _: &Material2dPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let dim_and_add_glow = BlendState {
            color: BlendComponent {
                src_factor: BlendFactor::One,
                dst_factor: BlendFactor::SrcAlpha,
                operation: BlendOperation::Add,
            },
            alpha: BlendComponent {
                src_factor: BlendFactor::Zero,
                dst_factor: BlendFactor::One,
                operation: BlendOperation::Add,
            },
        };
        let targets = descriptor.fragment.iter_mut().flat_map(|f| &mut f.targets);
        for target in targets.flatten() {
            target.blend = Some(dim_and_add_glow);
        }
        Ok(())
    }
}

fn spawn_darkness(
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Darkness>>,
    mut commands: Commands,
) {
    commands.spawn((
        DespawnOnExit(Screen::Gameplay),
        Mesh2d(meshes.add(Rectangle::from_length(DARKNESS_SIZE))),
        MeshMaterial2d(materials.add(Darkness {
            lights: Lights::default(),
            reaches: REACHES,
        })),
        Transform::from_xyz(0.0, 0.0, DARKNESS_Z),
    ));
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Sight {
    #[uniform(0)]
    lights: Lights,
    #[texture(10, sample_type = "float", filterable = false)]
    reaches: Handle<Image>,
}

impl LitMaterial for Sight {
    fn lights(&mut self) -> &mut Lights {
        &mut self.lights
    }
}

impl Material2d for Sight {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("light/sight.wesl")).with_source("embedded"),
        )
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

fn spawn_sight(
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Sight>>,
    mut commands: Commands,
) {
    commands.spawn((
        DespawnOnExit(Screen::Gameplay),
        Mesh2d(meshes.add(Rectangle::from_length(DARKNESS_SIZE))),
        MeshMaterial2d(materials.add(Sight {
            lights: Lights::default(),
            reaches: REACHES,
        })),
        Transform::from_xyz(0.0, 0.0, SIGHT_Z),
    ));
}

fn gather_lights(
    time: Res<GlowTime>,
    level: Res<Level>,
    lights: Query<(&GlobalTransform, &Light)>,
    player: Option<Single<&GlobalTransform, With<Player>>>,
    mut gathered: ResMut<Lights>,
    mut images: ResMut<Assets<Image>>,
) -> Result {
    let reaches;
    (*gathered, reaches) = gather(
        &level,
        player.map(|at| at.translation().truncate()),
        lights
            .iter()
            .map(|(at, light)| (at.translation().truncate(), *light)),
        time.seconds,
    );
    images.insert(&REACHES, reaches.picture())?;
    Ok(())
}

fn shine<M: LitMaterial>(
    gathered: Res<Lights>,
    lit: Single<&MeshMaterial2d<M>>,
    mut materials: ResMut<Assets<M>>,
) {
    if let Some(mut material) = materials.get_mut(&lit.0) {
        *material.lights() = gathered.clone();
    }
}

fn gather(
    level: &Level,
    eye: Option<Vec2>,
    lights: impl IntoIterator<Item = (Vec2, Light)>,
    seconds: f32,
) -> (Lights, Reaches) {
    let mut lights: Vec<_> = lights.into_iter().collect();
    lights.sort_by(|(_, a), (_, b)| b.radius.total_cmp(&a.radius));
    lights.truncate(MAX_LIGHTS);

    let mut reaches = Reaches::default();
    let sight = eye.map_or_else(Source::default, |eye| {
        let fan = reaches.cast(level, &[], eye, SIGHT_RADIUS, SIGHT_RAYS);
        Source::new(eye, SIGHT_RADIUS, Vec3::ZERO, fan)
    });
    let mut sources = [Source::default(); MAX_LIGHTS];
    for (source, (at, light)) in sources.iter_mut().zip(&lights) {
        let at = if level.clearance(*at) < OUT_OF_THE_WAY {
            level.clamp(*at, OUT_OF_THE_WAY)
        } else {
            *at
        };
        let rays = ((TAU * light.radius / BETWEEN_RAYS) as usize).clamp(1, MOST_RAYS);
        let fan = reaches.cast(level, level.obstacles(), at, light.radius, rays);
        let brightness = 1.0 - light.flicker * dip(seconds);
        *source = Source::new(at, light.radius, light.color.to_vec3() * brightness, fan);
    }
    let lights = Lights {
        count: UVec4::new(lights.len() as u32, 0, 0, 0),
        seconds: Vec4::splat(seconds),
        sight,
        sources,
    };
    (lights, reaches)
}

fn dip(seconds: f32) -> f32 {
    let wave = (seconds * 7.3).sin() + (seconds * 12.7).sin() + (seconds * 23.9).sin();
    0.5 + wave / 6.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        bolt::bolt,
        obstacle::{Kind, Obstacle},
        player::PlayerPlugin,
        testing::{FRAME, playing, run_frames},
    };

    const STEADY: Light = Light {
        color: LinearRgba::WHITE,
        radius: 100.0,
        flicker: 0.0,
    };

    fn shining(lights: impl IntoIterator<Item = (Vec2, Light)>, seconds: f32) -> Lights {
        gather(&Level::default(), None, lights, seconds).0
    }

    fn brightness(light: Light, seconds: f32) -> f32 {
        shining([(Vec2::ZERO, light)], seconds).sources[0].color.x
    }

    #[test]
    fn the_player_carries_a_lantern() {
        let mut app = playing((PlayerPlugin, hand_out_lights));
        let lantern = app
            .world_mut()
            .query_filtered::<&Light, With<Player>>()
            .single(app.world())
            .unwrap();
        assert_eq!(lantern, &LANTERN);
    }

    #[test]
    fn a_bolt_shines_in_its_own_color() {
        let mut app = playing(hand_out_lights);
        let bolt = app.world_mut().spawn(bolt(1.0, Vec2::ZERO, Vec2::X)).id();
        run_frames(&mut app, 1);
        let color = app.world().get::<Sprite>(bolt).unwrap().color;
        let light = app.world().get::<Light>(bolt).unwrap();
        assert_eq!(light.color, color.into());
    }

    #[test]
    fn a_light_shines_from_where_its_body_is() {
        let lights = shining([(Vec2::new(3.0, 4.0), STEADY)], 0.0);
        assert_eq!(lights.count.x, 1);
        assert_eq!(lights.sources[0].at, Vec4::new(3.0, 4.0, 100.0, 0.0));
    }

    #[test]
    fn a_flickering_light_dims_by_no_more_than_its_flicker() {
        let flickering = Light {
            flicker: 0.2,
            ..STEADY
        };
        let seen: Vec<f32> = (0..500)
            .map(|frame| brightness(flickering, frame as f32 / 60.0))
            .collect();
        let darkest = seen.iter().copied().fold(f32::MAX, f32::min);
        let brightest = seen.iter().copied().fold(f32::MIN, f32::max);
        assert!((0.8..0.85).contains(&darkest), "{darkest}");
        assert!((0.95..=1.0).contains(&brightest), "{brightest}");
    }

    #[test]
    fn lights_and_fog_stand_still_while_paused() {
        let mut app = playing(keep_glow_time);
        let seconds = |app: &App| app.world().resource::<GlowTime>().seconds;
        let set_pause = |app: &mut App, pause| {
            app.world_mut()
                .resource_mut::<NextState<Pause>>()
                .set(pause);
        };
        run_frames(&mut app, 3);
        let before = seconds(&app);
        assert!(before > 0.0);
        set_pause(&mut app, Pause::Paused);
        run_frames(&mut app, 5);
        assert_eq!(seconds(&app), before);
        set_pause(&mut app, Pause::Running);
        run_frames(&mut app, 1);
        assert!((seconds(&app) - before - FRAME).abs() < 0.001);
    }

    #[test]
    fn a_steady_light_does_not_change() {
        assert!((0..100).all(|frame| brightness(STEADY, frame as f32 / 60.0) == 1.0));
    }

    #[test]
    fn the_widest_lights_stay_lit_when_there_are_too_many() {
        let small = (
            Vec2::ZERO,
            Light {
                radius: 5.0,
                ..STEADY
            },
        );
        let crowd = std::iter::repeat_n(small, 2 * MAX_LIGHTS);
        let lights = shining(crowd.chain([(Vec2::ONE, STEADY)]), 0.0);
        assert_eq!(lights.count.x as usize, MAX_LIGHTS);
        assert_eq!(lights.sources[0].at.z, STEADY.radius);
    }

    #[test]
    fn what_explodes_on_a_wall_shines_from_in_front_of_it() {
        let level = Level::with_a_wall_from_100_to_160_open_around_y_250();
        let inside = Vec2::new(102.0, 0.0);
        let (lights, _) = gather(&level, None, [(inside, STEADY)], 0.0);
        assert!((90.0..100.0).contains(&lights.sources[0].at.x));
    }

    fn level_with_a_rock_from_60_to_140() -> Level {
        Level::with_obstacles(vec![Obstacle {
            kind: Kind::Rock,
            at: Vec2::new(100.0, 0.0),
            radius: 40.0,
        }])
    }

    #[test]
    fn what_explodes_on_an_obstacle_shines_from_in_front_of_it() {
        let level = level_with_a_rock_from_60_to_140();
        let (lights, _) = gather(&level, None, [(Vec2::new(62.0, 0.0), STEADY)], 0.0);
        assert!((58.0..60.0).contains(&lights.sources[0].at.x));
    }

    #[test]
    fn an_obstacle_stops_light_but_not_sight() {
        let level = level_with_a_rock_from_60_to_140();
        let rays = |level: &Level, eye, lights: &[(Vec2, Light)]| {
            let (_, reaches) = gather(level, eye, lights.iter().copied(), 0.0);
            reaches.picture().data
        };
        let open = Level::default();
        let lit = [(Vec2::ZERO, STEADY)];
        assert!(rays(&level, None, &lit) != rays(&open, None, &lit));
        let eye = Some(Vec2::ZERO);
        assert!(rays(&level, eye, &[]) == rays(&open, eye, &[]));
    }

    #[test]
    fn the_player_sees_as_far_as_walls_allow_and_everything_without_walls() {
        let walled = Level::with_a_wall_from_100_to_160_open_around_y_250();
        let rays = |level: &Level, eye| gather(level, eye, [], 0.0).0.sight.color.w;
        assert_eq!(rays(&walled, Some(Vec2::ZERO)), SIGHT_RAYS as f32);
        assert_eq!(rays(&walled, None), 0.0);
    }

    #[test]
    fn a_new_level_stops_sight_with_walls_of_its_own() {
        let mut app = playing((AssetPlugin::default(), PlayerPlugin, |app: &mut App| {
            app.init_asset::<Image>()
                .init_resource::<Lights>()
                .init_resource::<GlowTime>()
                .add_systems(PostUpdate, gather_lights);
        }));
        let rays = |app: &App| app.world().resource::<Lights>().sight.color.w;
        assert_eq!(rays(&app), SIGHT_RAYS as f32);
        let reaches = |app: &App| {
            let images = app.world().resource::<Assets<Image>>();
            images.get(&REACHES).unwrap().data.clone()
        };
        let before = reaches(&app);
        app.insert_resource(Level::with_maze(1));
        run_frames(&mut app, 1);
        assert!(reaches(&app) != before);
    }

    #[test]
    fn walls_stop_every_light_however_many_and_large_they_are() {
        let level = Level::with_a_wall_from_100_to_160_open_around_y_250();
        let huge = Light {
            radius: 1000.0,
            ..STEADY
        };
        let crowd = std::iter::repeat_n((Vec2::ZERO, huge), MAX_LIGHTS);
        let (lights, _) = gather(&level, Some(Vec2::ZERO), crowd, 0.0);
        for source in lights.sources {
            assert!(source.color.w > 0.0);
            assert!((source.at.w + source.color.w) as usize <= SPACE);
        }
    }
}
