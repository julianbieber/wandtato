//! Bolts: what enemies shoot at the player.

use bevy::prelude::*;

use super::{
    Phase, Step,
    arena::is_inside,
    camera::battlefield,
    combat::{Hit, Radius, touching},
    player::Player,
};

const SPEED: f32 = 220.0;
const RADIUS: f32 = 7.0;

pub struct BoltPlugin;

impl Plugin for BoltPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                fly.in_set(Step::Move),
                (strike, leave_battlefield).chain().in_set(Step::Collide),
            ),
        );
    }
}

#[derive(Component)]
pub struct Bolt {
    pub velocity: Vec2,
    damage: f32,
}

/// A complete bolt to spawn at `from`, flying straight through where `target` is now.
/// It lasts until it hits the player, leaves the arena or the [`battlefield`], or the
/// fight ends.
pub fn bolt(damage: f32, from: Vec2, target: Vec2) -> impl Bundle {
    (
        DespawnOnExit(Phase::Fighting),
        Bolt {
            velocity: (target - from).normalize_or(Vec2::X) * SPEED,
            damage,
        },
        Radius(RADIUS),
        Sprite::from_color(Color::srgb(0.5, 1.0, 0.4), Vec2::splat(2.0 * RADIUS)),
        Transform::from_translation(from.extend(1.0)),
    )
}

fn fly(time: Res<Time>, mut bolts: Query<(&mut Transform, &Bolt)>) {
    for (mut transform, bolt) in &mut bolts {
        transform.translation += (bolt.velocity * time.delta_secs()).extend(0.0);
    }
}

fn strike(
    player: Single<(Entity, &Transform, &Radius), With<Player>>,
    bolts: Query<(Entity, &Transform, &Radius, &Bolt)>,
    mut commands: Commands,
) {
    let (player, player_at, player_radius) = *player;
    for (entity, transform, radius, bolt) in &bolts {
        if touching(transform, *radius, player_at, *player_radius) {
            commands.trigger(Hit {
                entity: player,
                damage: bolt.damage,
            });
            commands.entity(entity).despawn();
        }
    }
}

fn leave_battlefield(
    player: Single<&Transform, With<Player>>,
    bolts: Query<(Entity, &Transform), With<Bolt>>,
    mut commands: Commands,
) {
    let battlefield = battlefield(player.translation.truncate());
    for (entity, transform) in &bolts {
        let at = transform.translation.truncate();
        if !is_inside(at, 0.0) || !battlefield.contains(at) {
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        Pause,
        arena::clamp_to_arena,
        camera::PICTURE,
        combat::{CombatPlugin, Health},
        enemy::{Enemy, EnemyPlugin, enemy},
        player::PlayerPlugin,
        testing::{FRAME, count, playing, run_frames},
    };

    const DAMAGE: f32 = 13.0;
    const FROM: Vec2 = Vec2::new(250.0, 0.0);
    const FRAMES_TO_CROSS: usize = 25;

    fn fight_with_bolt_at_player() -> App {
        let mut app = playing((CombatPlugin, PlayerPlugin, EnemyPlugin, BoltPlugin));
        app.world_mut().spawn(bolt(DAMAGE, FROM, Vec2::ZERO));
        app
    }

    fn damage_taken(app: &mut App) -> f32 {
        let health = app
            .world_mut()
            .query_filtered::<&Health, With<Player>>()
            .single(app.world())
            .unwrap();
        health.max - health.current
    }

    fn put_player_at(app: &mut App, position: Vec2) {
        app.world_mut()
            .query_filtered::<&mut Transform, With<Player>>()
            .single_mut(app.world_mut())
            .unwrap()
            .translation = position.extend(0.0);
    }

    fn bolt_at(app: &mut App) -> Vec2 {
        app.world_mut()
            .query_filtered::<&Transform, With<Bolt>>()
            .single(app.world())
            .unwrap()
            .translation
            .truncate()
    }

    #[test]
    fn a_bolt_hurts_a_player_who_stands_still_once_and_is_spent() {
        let mut app = fight_with_bolt_at_player();
        run_frames(&mut app, FRAMES_TO_CROSS);
        assert_eq!(damage_taken(&mut app), DAMAGE);
        assert_eq!(count::<Bolt>(&mut app), 0);
    }

    #[test]
    fn a_bolt_misses_a_player_who_steps_aside() {
        let mut app = fight_with_bolt_at_player();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        run_frames(&mut app, 2);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyW);
        run_frames(&mut app, FRAMES_TO_CROSS);
        assert!(bolt_at(&mut app).x < 0.0);
        assert_eq!(damage_taken(&mut app), 0.0);
    }

    #[test]
    fn a_bolt_flies_straight_at_where_it_was_aimed() {
        let mut app = fight_with_bolt_at_player();
        run_frames(&mut app, 1);
        let step = FROM - bolt_at(&mut app);
        assert!((step - Vec2::new(220.0 * FRAME, 0.0)).length() < 0.01);
    }

    #[test]
    fn a_bolt_passes_through_enemies() {
        let mut app = fight_with_bolt_at_player();
        let still = Enemy {
            speed: 0.0,
            damage: 0.0,
        };
        let between = app.world_mut().spawn(enemy(still, 10.0, FROM / 2.0)).id();
        run_frames(&mut app, FRAMES_TO_CROSS);
        assert_eq!(app.world().get::<Health>(between).unwrap().current, 10.0);
        assert_eq!(damage_taken(&mut app), DAMAGE);
    }

    #[test]
    fn a_bolt_is_gone_at_the_arena_edge() {
        for direction in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
            let mut app = playing((CombatPlugin, PlayerPlugin, BoltPlugin));
            let from = clamp_to_arena(direction * 1e6, 30.0);
            put_player_at(&mut app, from - 200.0 * direction);
            app.world_mut().spawn(bolt(DAMAGE, from, 2.0 * from));
            run_frames(&mut app, 1);
            assert_eq!(count::<Bolt>(&mut app), 1, "{direction}");
            run_frames(&mut app, 1);
            assert_eq!(count::<Bolt>(&mut app), 0, "{direction}");
        }
    }

    #[test]
    fn a_bolt_that_missed_is_gone_soon_after_it_left_the_picture() {
        let mut app = playing((CombatPlugin, PlayerPlugin, BoltPlugin));
        let from = Vec2::new(PICTURE.x / 2.0, 0.0);
        app.world_mut().spawn(bolt(DAMAGE, from, 2.0 * from));
        run_frames(&mut app, 2);
        assert_eq!(count::<Bolt>(&mut app), 1);
        run_frames(&mut app, 8);
        assert_eq!(count::<Bolt>(&mut app), 0);
    }

    #[test]
    fn a_bolt_stands_still_while_the_fight_is_paused() {
        let mut app = fight_with_bolt_at_player();
        run_frames(&mut app, 1);
        app.world_mut()
            .resource_mut::<NextState<Pause>>()
            .set(Pause::Paused);
        let before = bolt_at(&mut app);
        run_frames(&mut app, FRAMES_TO_CROSS);
        assert_eq!(bolt_at(&mut app), before);
        app.world_mut()
            .resource_mut::<NextState<Pause>>()
            .set(Pause::Running);
        run_frames(&mut app, 1);
        assert!(bolt_at(&mut app).x < before.x);
    }

    #[test]
    fn bolts_are_gone_when_the_fight_ends() {
        for over in [Phase::Break, Phase::Lost] {
            let mut app = fight_with_bolt_at_player();
            app.world_mut().resource_mut::<NextState<Phase>>().set(over);
            run_frames(&mut app, 1);
            assert_eq!(count::<Bolt>(&mut app), 0);
        }
    }
}
