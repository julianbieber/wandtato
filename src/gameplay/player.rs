//! The player's body: how the keyboard moves it, and the run ending with its health.

use bevy::prelude::*;

use super::{
    Phase, Step,
    arena::clamp_to_arena,
    combat::{Health, Killed, Radius},
    hud::Hud,
};
use crate::screens::Screen;

const RADIUS: f32 = 16.0;
const SPEED: f32 = 260.0;
const HEALTH: f32 = 100.0;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(show_health)
            .add_observer(lose_run)
            .add_systems(OnEnter(Screen::Gameplay), spawn_player)
            .add_systems(
                Update,
                (move_player.in_set(Step::Move), update_health_readout),
            );
    }
}

#[derive(Component)]
pub struct Player;

#[derive(Component)]
struct HealthReadout;

fn spawn_player(mut commands: Commands) {
    commands.spawn((
        DespawnOnExit(Screen::Gameplay),
        Player,
        Health::full(HEALTH),
        Radius(RADIUS),
        Sprite::from_color(Color::srgb(0.35, 0.75, 1.0), Vec2::splat(2.0 * RADIUS)),
    ));
}

fn move_player(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut player: Single<&mut Transform, With<Player>>,
) {
    let step = direction(&keys) * SPEED * time.delta_secs();
    let target = clamp_to_arena(player.translation.truncate() + step, RADIUS);
    player.translation = target.extend(player.translation.z);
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

fn show_health(hud: On<Add<Hud>>, mut commands: Commands) {
    commands.spawn((HealthReadout, Text::default(), ChildOf(hud.entity)));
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
        arena::ARENA_SIZE,
        combat::{CombatPlugin, Hit},
        hud::HudPlugin,
        testing::{FRAME, count, playing, run_frames},
    };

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
    fn opposite_keys_cancel_out() {
        let mut app = playing(PlayerPlugin);
        hold(&mut app, &[KeyCode::KeyA, KeyCode::ArrowRight], 3);
        assert_eq!(position(&mut app), Vec2::ZERO);
    }

    #[test]
    fn the_arena_edge_stops_the_player() {
        let mut app = playing(PlayerPlugin);
        hold(&mut app, &[KeyCode::KeyD], 100);
        assert_eq!(position(&mut app).x, ARENA_SIZE.x / 2.0 - RADIUS);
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
}
