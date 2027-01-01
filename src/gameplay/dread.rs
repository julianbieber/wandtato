//! What the player sees of being close to death: a failing lantern, and the edges of
//! the screen closing in on the ground.

use std::f32::consts::PI;

use bevy::{
    asset::{AssetPath, embedded_asset, embedded_path},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
    sprite_render::{AlphaMode2d, Material2d},
};

use super::{
    combat::Health,
    light::{GlowTime, LANTERN, Light, Lights, LitMaterial, REACHES, lit_material},
    player::Player,
};
use crate::screens::Screen;

const DREADFUL: f32 = 0.5;
const DYING: f32 = 0.25;

const LOST_RADIUS: f32 = 1.0 / 3.0;
const WORST_FLICKER: f32 = 0.6;

const RESTING_EDGE: f32 = 0.6;
const BEAT_EVERY: f32 = 1.3;
const SECOND_THUMP_AT: f32 = 0.32;
const THUMP_LENGTH: f32 = 0.45;

const ABOVE_GROUND: f32 = -5.0;
const EDGE_SIZE: f32 = 20_000.0;

/// Needs a renderer and [`LightPlugin`].
///
/// [`LightPlugin`]: super::light::LightPlugin
pub struct DreadPlugin;

impl Plugin for DreadPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "dread.wesl");
        app.add_plugins((lit_material::<Edge>, weaken_lantern))
            .add_systems(OnEnter(Screen::Gameplay), spawn_edge)
            .add_systems(Update, close_in);
    }
}

fn weaken_lantern(app: &mut App) {
    app.add_systems(Update, dim_lantern);
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Edge {
    #[uniform(0)]
    lights: Lights,
    #[texture(10, sample_type = "float", filterable = false)]
    reaches: Handle<Image>,
    #[uniform(1)]
    strength: Vec4,
}

impl LitMaterial for Edge {
    fn lights(&mut self) -> &mut Lights {
        &mut self.lights
    }
}

impl Material2d for Edge {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("dread.wesl")).with_source("embedded"),
        )
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

fn spawn_edge(
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Edge>>,
    mut commands: Commands,
) {
    commands.spawn((
        DespawnOnExit(Screen::Gameplay),
        Mesh2d(meshes.add(Rectangle::from_length(EDGE_SIZE))),
        MeshMaterial2d(materials.add(Edge {
            lights: Lights::default(),
            reaches: REACHES,
            strength: Vec4::ZERO,
        })),
        Transform::from_xyz(0.0, 0.0, ABOVE_GROUND),
    ));
}

fn dim_lantern(player: Single<(&Health, &mut Light), With<Player>>) {
    let (health, mut light) = player.into_inner();
    light.set_if_neq(lantern(share_left(health)));
}

fn close_in(
    time: Res<GlowTime>,
    health: Single<&Health, With<Player>>,
    edge: Single<&MeshMaterial2d<Edge>>,
    mut materials: ResMut<Assets<Edge>>,
) {
    if let Some(mut material) = materials.get_mut(&edge.0) {
        material.strength = Vec4::splat(edge_strength(share_left(&health), time.seconds));
    }
}

fn share_left(health: &Health) -> f32 {
    health.current / health.max
}

fn dread(share_left: f32) -> f32 {
    (1.0 - share_left / DREADFUL).clamp(0.0, 1.0)
}

fn lantern(share_left: f32) -> Light {
    let dread = dread(share_left);
    Light {
        radius: LANTERN.radius * (1.0 - LOST_RADIUS * dread),
        flicker: LANTERN.flicker.lerp(WORST_FLICKER, dread),
        ..LANTERN
    }
}

fn edge_strength(share_left: f32, seconds: f32) -> f32 {
    let resting = RESTING_EDGE * dread(share_left);
    if share_left > 0.0 && share_left < DYING {
        resting.lerp(1.0, heartbeat(seconds))
    } else {
        resting
    }
}

fn heartbeat(seconds: f32) -> f32 {
    let since_beat = seconds.rem_euclid(BEAT_EVERY);
    thump(since_beat).max(0.7 * thump(since_beat - SECOND_THUMP_AT))
}

fn thump(since: f32) -> f32 {
    let through = (since / THUMP_LENGTH).clamp(0.0, 1.0);
    (through.sqrt() * PI).sin().max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        Phase,
        player::PlayerPlugin,
        testing::{playing, run_frames},
        waves::WavesPlugin,
    };

    fn strongest_and_weakest_edge(share_left: f32) -> (f32, f32) {
        let seen = (0..600).map(|frame| edge_strength(share_left, frame as f32 / 60.0));
        seen.fold((f32::MIN, f32::MAX), |(most, least), now| {
            (most.max(now), least.min(now))
        })
    }

    fn run_with_lantern() -> (App, Entity) {
        let mut app = playing((PlayerPlugin, WavesPlugin, weaken_lantern));
        let player = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        app.world_mut().entity_mut(player).insert(LANTERN);
        (app, player)
    }

    #[test]
    fn down_to_half_health_nothing_shows() {
        for share_left in [1.0, 0.75, DREADFUL] {
            assert_eq!(lantern(share_left), LANTERN);
            assert_eq!(strongest_and_weakest_edge(share_left), (0.0, 0.0));
        }
    }

    #[test]
    fn below_half_health_every_hit_shrinks_the_lantern_and_makes_it_flicker_harder() {
        let steps = [0.5, 0.4, 0.3, 0.2, 0.1, 0.0].map(lantern);
        for step in steps.windows(2) {
            assert!(step[1].radius < step[0].radius);
            assert!(step[1].flicker > step[0].flicker);
        }
    }

    #[test]
    fn the_lantern_keeps_two_thirds_of_its_radius_and_never_goes_out() {
        let last = lantern(0.0);
        assert!((last.radius / LANTERN.radius - 2.0 / 3.0).abs() < 0.001);
        assert!(last.flicker < 1.0);
    }

    #[test]
    fn the_edge_closes_in_steadily_above_a_quarter_and_beats_below() {
        let (most, least) = strongest_and_weakest_edge(0.3);
        assert!(least > 0.0);
        assert_eq!(most, least);
        let (most, least) = strongest_and_weakest_edge(0.2);
        assert!(least > 0.0);
        assert!(most > 2.0 * least, "{most} against {least}");
        assert!(most <= 1.0);
    }

    #[test]
    fn a_dead_heart_does_not_beat() {
        let (most, least) = strongest_and_weakest_edge(0.0);
        assert_eq!(most, least);
    }

    #[test]
    fn the_end_of_the_wave_gives_the_lantern_its_light_back() {
        let (mut app, player) = run_with_lantern();
        app.world_mut().get_mut::<Health>(player).unwrap().current = 20.0;
        run_frames(&mut app, 1);
        let light = |app: &App| *app.world().get::<Light>(player).unwrap();
        assert!(light(&app).radius < 0.85 * LANTERN.radius);
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(Phase::Break);
        run_frames(&mut app, 1);
        assert_eq!(light(&app), LANTERN);
    }
}
