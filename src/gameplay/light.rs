//! Darkness over the arena, and the lights that push it back.
//!
//! Everything drawn in the world lies in the dark unless a [`Light`] reaches it.
//! Whatever is drawn at a height of two or more, and all UI, keeps its own
//! brightness.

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

use super::{Pause, bolt::Bolt, player::Player};
use crate::screens::Screen;

const DARKNESS_Z: f32 = 1.5;
const DARKNESS_SIZE: f32 = 20_000.0;
const MAX_LIGHTS: usize = 128;

/// What the player carries while unharmed.
pub const LANTERN: Light = Light {
    color: LinearRgba::rgb(1.6, 0.72, 0.1),
    radius: 380.0,
    flicker: 0.25,
};
const BOLT_REACH: f32 = 110.0;

/// Darkens the arena during a run. Gives the player a lantern and every bolt a light
/// of its own colour.
pub struct LightPlugin;

impl Plugin for LightPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "light.wesl");
        app.add_plugins((lit_material::<Darkness>, hand_out_lights, keep_glow_time))
            .add_systems(OnEnter(Screen::Gameplay), spawn_darkness);
    }
}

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
/// `light.wesl`, which expects them at binding 0 and is there only with [`LightPlugin`].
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
            shine::<M>
                .after(TransformSystems::Propagate)
                .before(AssetEventSystems),
        );
}

/// Makes its entity shine on the ground and bodies around it. Follows the entity, also
/// as the child of another, and may change at any time.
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
}

impl LitMaterial for Darkness {
    fn lights(&mut self) -> &mut Lights {
        &mut self.lights
    }
}

/// Every light that is drawn, as a shader reads it. None by default.
#[derive(ShaderType, Clone)]
pub struct Lights {
    count: UVec4,
    seconds: Vec4,
    sources: [Source; MAX_LIGHTS],
}

impl Default for Lights {
    fn default() -> Self {
        gather([], 0.0)
    }
}

#[derive(ShaderType, Clone, Copy, Default, PartialEq, Debug)]
struct Source {
    at: Vec4,
    color: Vec4,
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
        })),
        Transform::from_xyz(0.0, 0.0, DARKNESS_Z),
    ));
}

fn shine<M: LitMaterial>(
    time: Res<GlowTime>,
    lights: Query<(&GlobalTransform, &Light)>,
    lit: Single<&MeshMaterial2d<M>>,
    mut materials: ResMut<Assets<M>>,
) {
    if let Some(mut material) = materials.get_mut(&lit.0) {
        *material.lights() = gather(
            lights
                .iter()
                .map(|(at, light)| (at.translation().truncate(), *light)),
            time.seconds,
        );
    }
}

fn gather(lights: impl IntoIterator<Item = (Vec2, Light)>, seconds: f32) -> Lights {
    let mut lights: Vec<_> = lights.into_iter().collect();
    lights.sort_by(|(_, a), (_, b)| b.radius.total_cmp(&a.radius));
    lights.truncate(MAX_LIGHTS);

    let mut sources = [Source::default(); MAX_LIGHTS];
    for (source, (at, light)) in sources.iter_mut().zip(&lights) {
        let brightness = 1.0 - light.flicker * dip(seconds);
        *source = Source {
            at: at.extend(light.radius).extend(0.0),
            color: (light.color.to_vec3() * brightness).extend(0.0),
        };
    }
    Lights {
        count: UVec4::new(lights.len() as u32, 0, 0, 0),
        seconds: Vec4::splat(seconds),
        sources,
    }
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
        player::PlayerPlugin,
        testing::{FRAME, playing, run_frames},
    };

    const STEADY: Light = Light {
        color: LinearRgba::WHITE,
        radius: 100.0,
        flicker: 0.0,
    };

    fn brightness(light: Light, seconds: f32) -> f32 {
        gather([(Vec2::ZERO, light)], seconds).sources[0].color.x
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
        let lights = gather([(Vec2::new(3.0, 4.0), STEADY)], 0.0);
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
        let lights = gather(crowd.chain([(Vec2::ONE, STEADY)]), 0.0);
        assert_eq!(lights.count.x as usize, MAX_LIGHTS);
        assert_eq!(lights.sources[0].at.z, STEADY.radius);
    }
}
