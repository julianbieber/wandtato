//! Enemies: bodies that come after the player and hurt them.

use std::time::Duration;

use bevy::prelude::*;

use super::{
    Phase, Step,
    bolt::bolt,
    combat::{Health, Hit, Killed, Radius, touching},
    player::Player,
};

const BITE_PAUSE: Duration = Duration::from_millis(500);
const SPIT_PAUSE: Duration = Duration::from_secs(2);
const SPITTER_DISTANCE: f32 = 250.0;
const SPIT_RANGE: f32 = SPITTER_DISTANCE + 10.0;

pub struct EnemyPlugin;

impl Plugin for EnemyPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(remove_killed)
            .add_observer(arm_spitter)
            .add_systems(
                Update,
                (
                    chase.in_set(Step::Move),
                    spit.in_set(Step::Fire),
                    bite.in_set(Step::Collide),
                ),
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

#[derive(Component)]
struct Spitter(Timer);

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Grunt,
    Runner,
    Brute,
    /// Keeps its distance and shoots bolts, which deal its damage.
    Spitter,
}

/// What sets a [`Kind`] apart. Speed, health and damage are multiples of a grunt's.
pub struct Traits {
    pub speed: f32,
    pub health: f32,
    pub damage: f32,
    radius: f32,
    color: Color,
}

impl Kind {
    pub fn traits(self) -> Traits {
        match self {
            Kind::Grunt => Traits {
                speed: 1.0,
                health: 1.0,
                damage: 1.0,
                radius: 12.0,
                color: Color::srgb(0.52, 0.44, 0.36),
            },
            Kind::Runner => Traits {
                speed: 1.7,
                health: 0.5,
                damage: 1.0,
                radius: 9.0,
                color: Color::srgb(0.66, 0.57, 0.44),
            },
            Kind::Brute => Traits {
                speed: 0.55,
                health: 4.0,
                damage: 2.0,
                radius: 24.0,
                color: Color::srgb(0.4, 0.16, 0.13),
            },
            Kind::Spitter => Traits {
                speed: 1.0,
                health: 1.0,
                damage: 1.0,
                radius: 12.0,
                color: Color::srgb(0.46, 0.36, 0.5),
            },
        }
    }
}

/// A complete enemy to spawn at `position`, lasting until it is killed or the fight
/// ends. `grunt` and `grunt_health` are what a grunt would have; `kind` scales them.
pub fn enemy_of_kind(kind: Kind, grunt: Enemy, grunt_health: f32, position: Vec2) -> impl Bundle {
    let traits = kind.traits();
    let mut pause = Timer::new(BITE_PAUSE, TimerMode::Once);
    pause.finish();
    (
        DespawnOnExit(Phase::Fighting),
        kind,
        Enemy {
            speed: grunt.speed * traits.speed,
            damage: grunt.damage * traits.damage,
        },
        Health::full(grunt_health * traits.health),
        Radius(traits.radius),
        BitePause(pause),
        Sprite::from_color(traits.color, Vec2::splat(2.0 * traits.radius)),
        Transform::from_translation(position.extend(0.0)),
    )
}

/// A complete grunt to spawn at `position`.
#[cfg(test)]
pub fn enemy(enemy: Enemy, health: f32, position: Vec2) -> impl Bundle {
    enemy_of_kind(Kind::Grunt, enemy, health, position)
}

fn arm_spitter(added: On<Add<Kind>>, kinds: Query<&Kind>, mut commands: Commands) {
    if kinds.get(added.entity) == Ok(&Kind::Spitter) {
        commands
            .entity(added.entity)
            .insert(Spitter(Timer::new(SPIT_PAUSE, TimerMode::Once)));
    }
}

fn chase(
    time: Res<Time>,
    player: Single<&Transform, (With<Player>, Without<Enemy>)>,
    mut enemies: Query<(&mut Transform, &Enemy, Has<Spitter>)>,
) {
    let target = player.translation.truncate();
    for (mut transform, enemy, is_spitter) in &mut enemies {
        let position = transform.translation.truncate();
        let nearest = if is_spitter { SPITTER_DISTANCE } else { 0.0 };
        let left = (position.distance(target) - nearest).max(0.0);
        let next = position.move_towards(target, left.min(enemy.speed * time.delta_secs()));
        transform.translation = next.extend(transform.translation.z);
    }
}

fn spit(
    time: Res<Time>,
    player: Single<&Transform, With<Player>>,
    mut spitters: Query<(&Transform, &Enemy, &mut Spitter)>,
    mut commands: Commands,
) {
    let target = player.translation.truncate();
    for (transform, enemy, mut pause) in &mut spitters {
        let from = transform.translation.truncate();
        pause.0.tick(time.delta());
        if pause.0.is_finished() && from.distance(target) <= SPIT_RANGE {
            pause.0.reset();
            commands.spawn(bolt(enemy.damage, from, target));
        }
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
        bolt::{Bolt, BoltPlugin},
        combat::CombatPlugin,
        player::PlayerPlugin,
        testing::{FRAME, count, playing, run_frames},
    };

    const GRUNT: Enemy = Enemy {
        speed: 50.0,
        damage: 10.0,
    };

    fn arena_with_enemy_at(position: Vec2) -> (App, Entity) {
        arena_with(Kind::Grunt, position)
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

    fn arena_with(kind: Kind, position: Vec2) -> (App, Entity) {
        let mut app = playing((CombatPlugin, PlayerPlugin, EnemyPlugin));
        let entity = app
            .world_mut()
            .spawn(enemy_of_kind(kind, GRUNT, 10.0, position))
            .id();
        (app, entity)
    }

    #[test]
    fn a_runner_overtakes_a_grunt_and_a_brute_falls_behind() {
        let distance_after_a_second = |kind| {
            let (mut app, entity) = arena_with(kind, Vec2::new(300.0, 0.0));
            run_frames(&mut app, 10);
            300.0 - app.world().get::<Transform>(entity).unwrap().translation.x
        };
        assert!((distance_after_a_second(Kind::Grunt) - 50.0).abs() < 0.01);
        assert!((distance_after_a_second(Kind::Runner) - 85.0).abs() < 0.01);
        assert!((distance_after_a_second(Kind::Brute) - 27.5).abs() < 0.01);
    }

    #[test]
    fn a_runner_dies_to_half_the_damage_and_a_brute_to_four_times_as_much() {
        for (kind, health) in [
            (Kind::Runner, 5.0),
            (Kind::Grunt, 10.0),
            (Kind::Brute, 40.0),
        ] {
            let (mut app, entity) = arena_with(kind, Vec2::new(300.0, 0.0));
            let mut survivors_of = |damage| {
                app.world_mut().trigger(Hit { entity, damage });
                run_frames(&mut app, 1);
                count::<Enemy>(&mut app)
            };
            assert_eq!(survivors_of(health - 1.0), 1, "{kind:?} died early");
            assert_eq!(survivors_of(1.0), 0, "{kind:?} lived on");
        }
    }

    #[test]
    fn a_brute_hurts_twice_as_much_as_the_others() {
        for (kind, damage) in [
            (Kind::Grunt, 10.0),
            (Kind::Runner, 10.0),
            (Kind::Brute, 20.0),
        ] {
            let (mut app, _) = arena_with(kind, Vec2::ZERO);
            let full = player_health(&mut app);
            run_frames(&mut app, 1);
            assert_eq!(player_health(&mut app), full - damage, "{kind:?}");
        }
    }

    #[test]
    fn every_kind_is_drawn_as_large_as_it_is_and_in_its_own_colour() {
        let looks = [Kind::Runner, Kind::Grunt, Kind::Brute, Kind::Spitter].map(|kind| {
            let (app, entity) = arena_with(kind, Vec2::new(300.0, 0.0));
            let Radius(radius) = *app.world().get::<Radius>(entity).unwrap();
            let sprite = app.world().get::<Sprite>(entity).unwrap();
            assert_eq!(sprite.custom_size, Some(Vec2::splat(2.0 * radius)));
            (radius, sprite.color)
        });
        let [runner, grunt, brute, spitter] = looks;
        assert!(runner.0 < grunt.0);
        assert_eq!(brute.0, 2.0 * grunt.0);
        assert!(runner.1 != grunt.1 && grunt.1 != brute.1 && brute.1 != runner.1);
        assert!(
            [runner, grunt, brute]
                .iter()
                .all(|kind| kind.1 != spitter.1)
        );
    }

    #[test]
    fn a_spitter_walks_up_to_its_distance_and_stands_there() {
        let (mut app, entity) = arena_with(Kind::Spitter, Vec2::new(300.0, 0.0));
        let mut x_after = |frames| {
            run_frames(&mut app, frames);
            app.world().get::<Transform>(entity).unwrap().translation.x
        };
        assert!((x_after(1) - (300.0 - GRUNT.speed * FRAME)).abs() < 0.01);
        assert!((x_after(20) - 250.0).abs() < 0.01);
        assert!((x_after(20) - 250.0).abs() < 0.01);
    }

    #[test]
    fn a_spitter_in_range_spits_every_two_seconds_and_the_others_never_do() {
        for (kind, expected) in [
            (Kind::Spitter, [0, 1, 1, 2]),
            (Kind::Grunt, [0; 4]),
            (Kind::Runner, [0; 4]),
            (Kind::Brute, [0; 4]),
        ] {
            let (mut app, _) = arena_with(kind, Vec2::new(250.0, 0.0));
            for (frames, bolts) in [18, 4, 14, 6].into_iter().zip(expected) {
                run_frames(&mut app, frames);
                assert_eq!(count::<Bolt>(&mut app), bolts, "{kind:?}");
            }
        }
    }

    #[test]
    fn a_spitter_too_far_away_holds_its_bolt() {
        let (mut app, _) = arena_with(Kind::Spitter, Vec2::new(500.0, 0.0));
        run_frames(&mut app, 40);
        assert_eq!(count::<Bolt>(&mut app), 0);
    }

    #[test]
    fn a_spitter_hurts_a_player_who_stands_still_from_afar() {
        let (mut app, _) = arena_with(Kind::Spitter, Vec2::new(250.0, 0.0));
        app.add_plugins(BoltPlugin);
        let full = player_health(&mut app);
        run_frames(&mut app, 35);
        assert_eq!(player_health(&mut app), full - GRUNT.damage);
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
