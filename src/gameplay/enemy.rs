//! Enemies: bodies that chase the player and hurt them on contact.

use std::time::Duration;

use bevy::prelude::*;

use super::{
    Step,
    combat::{Health, Hit, Killed, Radius, touching},
    player::Player,
};
use crate::screens::Screen;

const RADIUS: f32 = 12.0;
const BITE_PAUSE: Duration = Duration::from_millis(500);

pub struct EnemyPlugin;

impl Plugin for EnemyPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(remove_killed).add_systems(
            Update,
            (chase.in_set(Step::Move), bite.in_set(Step::Collide)),
        );
    }
}

/// A body that chases the player. Its [`Health`] is separate.
#[derive(Component, Clone, Copy)]
pub struct Enemy {
    pub speed: f32,
    /// Dealt on contact, and again at a steady pace for as long as contact lasts.
    pub damage: f32,
}

#[derive(Component)]
struct BitePause(Timer);

/// A complete enemy to spawn at `position`, lasting until it is killed or the run is
/// left.
pub fn enemy(enemy: Enemy, health: f32, position: Vec2) -> impl Bundle {
    let mut pause = Timer::new(BITE_PAUSE, TimerMode::Once);
    pause.finish();
    (
        DespawnOnExit(Screen::Gameplay),
        enemy,
        Health::full(health),
        Radius(RADIUS),
        BitePause(pause),
        Sprite::from_color(Color::srgb(0.9, 0.3, 0.3), Vec2::splat(2.0 * RADIUS)),
        Transform::from_translation(position.extend(0.0)),
    )
}

fn chase(
    time: Res<Time>,
    player: Single<&Transform, (With<Player>, Without<Enemy>)>,
    mut enemies: Query<(&mut Transform, &Enemy)>,
) {
    for (mut transform, enemy) in &mut enemies {
        let position = transform.translation.truncate();
        let next = position.move_towards(
            player.translation.truncate(),
            enemy.speed * time.delta_secs(),
        );
        transform.translation = next.extend(transform.translation.z);
    }
}

fn bite(
    time: Res<Time>,
    player: Single<(Entity, &Transform, &Radius), With<Player>>,
    mut enemies: Query<(&Transform, &Radius, &Enemy, &mut BitePause)>,
    mut commands: Commands,
) {
    let (entity, player_at, player_radius) = *player;
    for (transform, radius, enemy, mut pause) in &mut enemies {
        pause.0.tick(time.delta());
        if pause.0.is_finished() && touching(transform, *radius, player_at, *player_radius) {
            pause.0.reset();
            commands.trigger(Hit {
                entity,
                damage: enemy.damage,
            });
        }
    }
}

fn remove_killed(killed: On<Killed>, enemies: Query<(), With<Enemy>>, mut commands: Commands) {
    if enemies.contains(killed.entity) {
        commands.entity(killed.entity).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        combat::CombatPlugin,
        player::PlayerPlugin,
        testing::{FRAME, count, playing, run_frames},
    };

    const GRUNT: Enemy = Enemy {
        speed: 50.0,
        damage: 10.0,
    };

    fn arena_with_enemy_at(position: Vec2) -> (App, Entity) {
        let mut app = playing((CombatPlugin, PlayerPlugin, EnemyPlugin));
        let entity = app.world_mut().spawn(enemy(GRUNT, 10.0, position)).id();
        (app, entity)
    }

    fn player_health(app: &mut App) -> f32 {
        app.world_mut()
            .query_filtered::<&Health, With<Player>>()
            .single(app.world())
            .unwrap()
            .current
    }

    #[test]
    fn an_enemy_walks_towards_the_player() {
        let (mut app, entity) = arena_with_enemy_at(Vec2::new(200.0, 0.0));
        run_frames(&mut app, 1);
        let x = app.world().get::<Transform>(entity).unwrap().translation.x;
        assert!((x - (200.0 - GRUNT.speed * FRAME)).abs() < 0.01);
    }

    #[test]
    fn contact_hurts_at_a_steady_pace_and_not_every_frame() {
        let (mut app, _) = arena_with_enemy_at(Vec2::ZERO);
        let full = player_health(&mut app);
        run_frames(&mut app, 1);
        assert_eq!(player_health(&mut app), full - GRUNT.damage);
        run_frames(&mut app, 3);
        assert_eq!(player_health(&mut app), full - GRUNT.damage);
        run_frames(&mut app, 3);
        assert_eq!(player_health(&mut app), full - 2.0 * GRUNT.damage);
    }

    #[test]
    fn a_killed_enemy_is_removed() {
        let (mut app, entity) = arena_with_enemy_at(Vec2::new(200.0, 0.0));
        app.world_mut().trigger(Hit {
            entity,
            damage: 10.0,
        });
        run_frames(&mut app, 1);
        assert_eq!(count::<Enemy>(&mut app), 0);
    }
}
