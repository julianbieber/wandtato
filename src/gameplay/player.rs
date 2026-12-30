//! The player's body and how the keyboard moves it.

use bevy::prelude::*;

use super::arena::clamp_to_arena;
use crate::screens::Screen;

const RADIUS: f32 = 16.0;
const SPEED: f32 = 260.0;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Gameplay), spawn_player)
            .add_systems(Update, move_player.run_if(in_state(Screen::Gameplay)));
    }
}

#[derive(Component)]
pub struct Player;

fn spawn_player(mut commands: Commands) {
    commands.spawn((
        DespawnOnExit(Screen::Gameplay),
        Player,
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::{state::app::StatesPlugin, time::TimeUpdateStrategy};

    use super::*;
    use crate::gameplay::arena::ARENA_SIZE;

    fn playing() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, PlayerPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                100,
            )))
            .init_resource::<ButtonInput<KeyCode>>()
            .insert_state(Screen::Gameplay);
        app.update();
        app
    }

    fn hold(app: &mut App, keys: &[KeyCode], frames: usize) {
        for key in keys {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(*key);
        }
        for _ in 0..frames {
            app.update();
        }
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
            let mut app = playing();
            hold(&mut app, &[key], 1);
            assert!(position(&mut app).abs_diff_eq(Vec2::new(0.0, SPEED * 0.1), 0.01));
        }
    }

    #[test]
    fn a_diagonal_is_no_faster_than_a_straight_line() {
        let mut app = playing();
        hold(&mut app, &[KeyCode::KeyD, KeyCode::KeyS], 1);
        assert!((position(&mut app).length() - SPEED * 0.1).abs() < 0.01);
    }

    #[test]
    fn opposite_keys_cancel_out() {
        let mut app = playing();
        hold(&mut app, &[KeyCode::KeyA, KeyCode::ArrowRight], 3);
        assert_eq!(position(&mut app), Vec2::ZERO);
    }

    #[test]
    fn the_arena_edge_stops_the_player() {
        let mut app = playing();
        hold(&mut app, &[KeyCode::KeyD], 100);
        assert_eq!(position(&mut app).x, ARENA_SIZE.x / 2.0 - RADIUS);
    }

    #[test]
    fn leaving_the_screen_removes_the_player() {
        let mut app = playing();
        app.world_mut()
            .resource_mut::<NextState<Screen>>()
            .set(Screen::Main);
        app.update();
        let players = app.world_mut().query::<&Player>().iter(app.world()).count();
        assert_eq!(players, 0);
    }
}
