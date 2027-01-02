//! The player's body: what it is capable of, how the keyboard moves it, and the run
//! ending with its health.

use bevy::prelude::*;

use super::{
    Phase, Step,
    arena::Level,
    combat::{Health, Killed, Radius},
    enemy::Sliding,
    hud::HealthReadout,
};
use crate::screens::Screen;

pub const RADIUS: f32 = 16.0;
const SPEED: f32 = 260.0;
const HEALTH: f32 = 100.0;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(lose_run)
            .add_systems(OnEnter(Screen::Gameplay), spawn_player)
            .add_systems(
                Update,
                (move_player.in_set(Step::Move), update_health_readout),
            );
    }
}

#[derive(Component)]
#[require(Stats, Pace)]
pub struct Player;

/// What the player's body can do besides taking hits. The default is what every run
/// starts with.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub struct Stats {
    /// In units per second.
    pub speed: f32,
    /// How near the edge of a piece of gold has to be to the player's centre to be
    /// picked up.
    pub reach: f32,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            speed: SPEED,
            reach: RADIUS,
        }
    }
}

/// The velocity at which the player moved in this frame.
#[derive(Component, Default)]
pub struct Pace(pub Vec2);

/// Keeps the player from walking at the full speed of their [`Stats`].
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub struct Hindered {
    pub speed_kept: f32,
    /// How much longer the player cannot walk at all, in seconds.
    pub held_for: f32,
}

fn spawn_player(mut commands: Commands) {
    commands.spawn((
        DespawnOnExit(Screen::Gameplay),
        Player,
        Health::full(HEALTH),
        Radius(RADIUS),
        Sprite::from_color(Color::srgb(0.4, 0.49, 0.6), Vec2::splat(2.0 * RADIUS)),
    ));
}

fn move_player(
    level: Res<Level>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    player: Single<
        (
            &mut Transform,
            &mut Pace,
            &Stats,
            Option<&Hindered>,
            Option<&mut Sliding>,
        ),
        With<Player>,
    >,
) {
    let (mut at, mut pace, stats, hindered, sliding) = player.into_inner();
    let speed = stats.speed * hindered.map_or(1.0, |it| it.speed_kept);
    let own = direction(&keys) * speed;
    let seconds = time.delta_secs();
    let from = at.translation.truncate();
    let target = match sliding {
        Some(mut sliding) => sliding.slide(own, &level, from, RADIUS, seconds),
        None => level.walk(from, from + own * seconds, RADIUS),
    };
    pace.0 = (target - from) / seconds.max(f32::EPSILON);
    at.translation = target.extend(at.translation.z);
}

fn direction(keys: &ButtonInput<KeyCode>) -> Vec2 {
    let axis = |negative: [KeyCode; 2], positive: [KeyCode; 2]| {
        f32::from(keys.any_pressed(positive)) - f32::from(keys.any_pressed(negative))
    };
    Vec2::new(
        axis(
            [KeyCode::KeyA, KeyCode::ArrowLeft],
            [KeyCode::KeyD, KeyCode::ArrowRight],
        ),
        axis(
            [KeyCode::KeyS, KeyCode::ArrowDown],
            [KeyCode::KeyW, KeyCode::ArrowUp],
        ),
    )
    .normalize_or_zero()
}

fn lose_run(
    killed: On<Killed>,
    players: Query<(), With<Player>>,
    mut next: ResMut<NextState<Phase>>,
) {
    if players.contains(killed.entity) {
        next.set(Phase::Lost);
    }
}

fn update_health_readout(
    health: Single<&Health, With<Player>>,
    mut readout: Single<&mut Text, With<HealthReadout>>,
) {
    let text = format!("Health {:.0}/{:.0}", health.current, health.max);
    readout.set_if_neq(Text(text));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        arena::Level,
        combat::{CombatPlugin, Hit},
        hud::HudPlugin,
        obstacle::{self, Obstacle},
        testing::{FRAME, count, playing, run_frames},
    };

    #[test]
    fn the_player_slides_around_a_rock_in_the_way() {
        let mut app = playing((CombatPlugin, HudPlugin, PlayerPlugin));
        app.insert_resource(Level::with_obstacles(vec![Obstacle {
            kind: obstacle::Kind::Rock,
            at: Vec2::new(120.0, -5.0),
            radius: 40.0,
        }]));
        for _ in 0..20 {
            hold(&mut app, &[KeyCode::KeyD], 1);
            let at = position(&mut app);
            let level = app.world().resource::<Level>();
            assert!(level.has_room(at, RADIUS), "{at}");
        }
        assert!(position(&mut app).x > 200.0);
    }

    fn hold(app: &mut App, keys: &[KeyCode], frames: usize) {
        for key in keys {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(*key);
        }
        run_frames(app, frames);
    }

    fn position(app: &mut App) -> Vec2 {
        app.world_mut()
            .query_filtered::<&Transform, With<Player>>()
            .single(app.world())
            .unwrap()
            .translation
            .truncate()
    }

    #[test]
    fn wasd_and_arrows_move_the_same_way() {
        for key in [KeyCode::KeyW, KeyCode::ArrowUp] {
            let mut app = playing(PlayerPlugin);
            hold(&mut app, &[key], 1);
            assert!(position(&mut app).abs_diff_eq(Vec2::new(0.0, SPEED * FRAME), 0.01));
        }
    }

    #[test]
    fn a_diagonal_is_no_faster_than_a_straight_line() {
        let mut app = playing(PlayerPlugin);
        hold(&mut app, &[KeyCode::KeyD, KeyCode::KeyS], 1);
        assert!((position(&mut app).length() - SPEED * FRAME).abs() < 0.01);
    }

    #[test]
    fn more_speed_moves_the_player_further() {
        let mut app = playing(PlayerPlugin);
        app.world_mut()
            .query::<&mut Stats>()
            .single_mut(app.world_mut())
            .unwrap()
            .speed = 2.0 * SPEED;
        hold(&mut app, &[KeyCode::KeyD], 1);
        assert!((position(&mut app).x - 2.0 * SPEED * FRAME).abs() < 0.01);
    }

    #[test]
    fn opposite_keys_cancel_out() {
        let mut app = playing(PlayerPlugin);
        hold(&mut app, &[KeyCode::KeyA, KeyCode::ArrowRight], 3);
        assert_eq!(position(&mut app), Vec2::ZERO);
    }

    #[test]
    fn the_arena_edge_stops_the_player() {
        let mut app = playing(PlayerPlugin);
        hold(&mut app, &[KeyCode::KeyD], 100);
        let furthest = Level::default().clamp(Vec2::new(1e6, 0.0), RADIUS);
        assert_eq!(position(&mut app), furthest);
    }

    #[test]
    fn leaving_the_screen_removes_the_player() {
        let mut app = playing(PlayerPlugin);
        app.world_mut()
            .resource_mut::<NextState<Screen>>()
            .set(Screen::Main);
        app.update();
        assert_eq!(count::<Player>(&mut app), 0);
    }

    #[test]
    fn the_run_is_lost_when_health_reaches_zero() {
        let mut app = playing((CombatPlugin, HudPlugin, PlayerPlugin));
        let entity = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        let mut hit = |damage| {
            app.world_mut().trigger(Hit { entity, damage });
            run_frames(&mut app, 2);
            let readout = app
                .world_mut()
                .query_filtered::<&Text, With<HealthReadout>>()
                .single(app.world())
                .unwrap()
                .0
                .clone();
            (readout, *app.world().resource::<State<Phase>>().get())
        };
        assert_eq!(hit(60.0), ("Health 40/100".into(), Phase::Fighting));
        assert_eq!(hit(60.0), ("Health 0/100".into(), Phase::Lost));
    }

    #[test]
    fn a_wall_stops_the_player_and_an_opening_lets_them_through() {
        for (y, furthest) in [(0.0, 84.0), (250.0, 200.0)] {
            let mut app = playing(PlayerPlugin);
            app.insert_resource(Level::with_a_wall_from_100_to_160_open_around_y_250());
            app.world_mut()
                .query_filtered::<&mut Transform, With<Player>>()
                .single_mut(app.world_mut())
                .unwrap()
                .translation
                .y = y;
            hold(&mut app, &[KeyCode::KeyD], 20);
            let x = position(&mut app).x;
            assert!(x > furthest - 1.0, "{x} at {y}");
            assert_eq!(x > 100.0, y > 0.0);
        }
    }
}
