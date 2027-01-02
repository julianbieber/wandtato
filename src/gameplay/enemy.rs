//! Enemies: bodies that find their way to the player and hurt them.

use std::time::Duration;

use bevy::prelude::*;

use super::{
    Phase, Step,
    arena::Level,
    bolt::{self, bolt},
    boss::Boss,
    combat::{Health, Hit, Killed, Radius, touching},
    matter::Grains,
    player::Player,
    ways::{Ways, find_ways, keep_ways},
};

const BITE_PAUSE: Duration = Duration::from_millis(500);
const SPIT_PAUSE: Duration = Duration::from_secs(2);
const SPITTER_DISTANCE: f32 = 250.0;
const SPIT_RANGE: f32 = SPITTER_DISTANCE + 10.0;
const SHOVING_ROUNDS: usize = 8;
const NOTICED_WITHIN: f32 = 420.0;
const SLOWED_PER_SECOND: f32 = 4.0;
const GRIP_PER_SECOND: f32 = 1.2;
const SLOWEST_THROWN: f32 = 40.0;
const GOLDEN_ANGLE: f32 = 2.399_963;

pub struct EnemyPlugin;

impl Plugin for EnemyPlugin {
    fn build(&self, app: &mut App) {
        keep_ways(app);
        app.init_resource::<Grains>()
            .add_observer(remove_killed)
            .add_observer(arm_spitter)
            .add_systems(
                Update,
                (
                    (
                        wake.after(find_ways),
                        chase,
                        be_thrown,
                        (slide, keep_apart).chain().in_set(KeepApart),
                    )
                        .chain()
                        .in_set(Step::Move),
                    spit.in_set(Step::Fire),
                    bite.in_set(Step::Collide),
                ),
            );
    }
}

/// When enemies that overlap are pushed out of each other, the smaller one further.
/// Whatever moves an enemy runs before it.
#[derive(SystemSet, Clone, PartialEq, Eq, Hash, Debug)]
pub struct KeepApart;

/// A body that chases the player. Its [`Health`] is separate.
#[derive(Component, Clone, Copy)]
pub struct Enemy {
    pub speed: f32,
    /// Dealt on contact, and again at a steady pace for as long as contact lasts.
    pub damage: f32,
}

/// Where an enemy stood before it walked in this frame. Whatever puts an enemy
/// elsewhere without walking it there has to set this to the new place, or shots hit
/// the enemy anywhere in between.
#[derive(Component)]
pub struct WalkedFrom(pub Vec2);

/// Flies off with this velocity, slower and slower, on top of its own steps. Gone when it
/// has come to a stop.
#[derive(Component)]
pub struct Thrown(pub Vec2);

/// Gets going, turns and stops only slowly. Moves at this velocity, which follows the
/// own steps of the enemy or the player.
#[derive(Component)]
pub struct Sliding(pub Vec2);

impl Sliding {
    /// Where a body of `radius` that would walk at the velocity `own` gets to instead.
    pub fn slide(
        &mut self,
        own: Vec2,
        level: &Level,
        from: Vec2,
        radius: f32,
        seconds: f32,
    ) -> Vec2 {
        if seconds <= 0.0 {
            return from;
        }
        let follows = 1.0 - (-GRIP_PER_SECOND * seconds).exp();
        let velocity = self.0.lerp(own, follows);
        let at = level.walk(from, from + velocity * seconds, radius);
        self.0 = (at - from) / seconds;
        at
    }
}

/// Stands where it is until it is hurt or thrown or the player comes into its sight.
#[derive(Component)]
pub struct Asleep;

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
    /// Belongs into a complete [`boss`](super::boss::boss), which walks by rules of its own.
    Boss,
}

/// What sets a [`Kind`] apart. Speed, health and damage are multiples of a grunt's.
pub struct Traits {
    pub speed: f32,
    pub health: f32,
    pub damage: f32,
    pub radius: f32,
    color: Color,
}

impl Kind {
    /// Whether wind moves it.
    pub fn is_light(self) -> bool {
        match self {
            Kind::Grunt | Kind::Runner | Kind::Spitter => true,
            Kind::Brute | Kind::Boss => false,
        }
    }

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
            Kind::Boss => Traits {
                speed: 0.5,
                health: 12.0,
                damage: 2.0,
                radius: 48.0,
                color: Color::srgb(0.56, 0.47, 0.45),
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
        WalkedFrom(position),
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

fn wake(
    player: Single<&Transform, With<Player>>,
    level: Res<Level>,
    sleepers: Query<(Entity, &Transform, &Health, Has<Thrown>), With<Asleep>>,
    mut commands: Commands,
) {
    let player = player.translation.truncate();
    for (sleeper, at, health, is_thrown) in &sleepers {
        let at = at.translation.truncate();
        let is_noticed =
            || at.distance(player) <= NOTICED_WITHIN && level.has_free_line(at, player, 0.0);
        if is_thrown || health.current < health.max || is_noticed() {
            commands.entity(sleeper).remove::<Asleep>();
        }
    }
}

fn chase(
    time: Res<Time>,
    player: Single<&Transform, (With<Player>, Without<Enemy>)>,
    level: Res<Level>,
    ways: Res<Ways>,
    mut enemies: Query<
        (
            &mut Transform,
            &mut WalkedFrom,
            &Enemy,
            &Radius,
            Has<Spitter>,
        ),
        (Without<Asleep>, Without<Boss>),
    >,
) {
    let target = player.translation.truncate();
    for (mut transform, mut walked_from, enemy, radius, is_spitter) in &mut enemies {
        let from = transform.translation.truncate();
        walked_from.0 = from;
        let step = enemy.speed * time.delta_secs();
        let left = from.distance(target) - kept_distance(is_spitter);
        let to = if is_spitter && left <= 0.0 && can_be_spat_at(&level, target, from) {
            from
        } else if ways.is_straight(&level, from, radius.0) {
            from.move_towards(target, step.min(left.max(0.0)))
        } else {
            let next = ways
                .step_to_player(&level, from, radius.0)
                .unwrap_or(target);
            from.move_towards(next, step)
        };
        transform.translation = level
            .walk(from, to, radius.0)
            .extend(transform.translation.z);
    }
}

fn be_thrown(
    time: Res<Time>,
    level: Res<Level>,
    mut enemies: Query<(Entity, &mut Transform, &Radius, &mut Thrown)>,
    mut commands: Commands,
) {
    for (enemy, mut transform, radius, mut thrown) in &mut enemies {
        let from = transform.translation.truncate();
        let to = from + thrown.0 * time.delta_secs();
        let at = level.walk(from, to, radius.0);
        transform.translation = at.extend(transform.translation.z);
        thrown.0 *= (-SLOWED_PER_SECOND * time.delta_secs()).exp();
        if thrown.0.length() < SLOWEST_THROWN {
            commands.entity(enemy).remove::<Thrown>();
        }
    }
}

fn slide(
    time: Res<Time>,
    level: Res<Level>,
    mut enemies: Query<
        (
            &mut Transform,
            &WalkedFrom,
            &Radius,
            &mut Sliding,
            Has<Thrown>,
        ),
        (With<Enemy>, Without<Asleep>),
    >,
) {
    let seconds = time.delta_secs();
    if seconds <= 0.0 {
        return;
    }
    for (mut transform, walked_from, radius, mut sliding, is_thrown) in &mut enemies {
        let from = walked_from.0;
        let own = (transform.translation.truncate() - from) / seconds;
        if is_thrown {
            sliding.0 = own;
            continue;
        }
        let at = sliding.slide(own, &level, from, radius.0, seconds);
        transform.translation = at.extend(transform.translation.z);
    }
}

fn can_be_spat_at(level: &Level, player: Vec2, from: Vec2) -> bool {
    level.has_free_line(from, player, bolt::RADIUS)
}

fn kept_distance(is_spitter: bool) -> f32 {
    if is_spitter { SPITTER_DISTANCE } else { 0.0 }
}

struct Body {
    at: Vec2,
    radius: f32,
    kept_distance: f32,
}

impl Body {
    fn weight(&self) -> f32 {
        self.radius.powi(3)
    }

    fn shove(&mut self, by: Vec2, player: Vec2) {
        let nearest = self.at.distance(player).min(self.kept_distance);
        let away = self.at + by - player;
        self.at = player + away.clamp_length_min(nearest);
    }
}

fn keep_apart(
    level: Res<Level>,
    player: Single<&Transform, (With<Player>, Without<Enemy>)>,
    mut enemies: Query<(&mut Transform, &Radius, Has<Spitter>), With<Enemy>>,
) {
    let player = player.translation.truncate();
    let mut bodies: Vec<Body> = enemies
        .iter()
        .map(|(transform, radius, is_spitter)| Body {
            at: transform.translation.truncate(),
            radius: radius.0,
            kept_distance: kept_distance(is_spitter),
        })
        .collect();
    for _ in 0..SHOVING_ROUNDS {
        let before: Vec<Vec2> = bodies.iter().map(|body| body.at).collect();
        shove_apart(&mut bodies, player);
        for (body, before) in bodies.iter_mut().zip(before) {
            body.at = level.walk(before, body.at, body.radius);
        }
    }
    for ((mut transform, ..), body) in enemies.iter_mut().zip(&bodies) {
        transform.translation = body.at.extend(transform.translation.z);
    }
}

fn shove_apart(bodies: &mut [Body], player: Vec2) {
    for index in 1..bodies.len() {
        let (others, rest) = bodies.split_at_mut(index);
        let body = &mut rest[0];
        for other in others {
            let between = body.at - other.at;
            let reach = body.radius + other.radius;
            if between.length_squared() >= reach * reach {
                continue;
            }
            let overlap = reach - between.length();
            let apart = between.normalize_or(Vec2::from_angle(index as f32 * GOLDEN_ANGLE));
            let share = other.weight() / (body.weight() + other.weight());
            body.shove(apart * overlap * share, player);
            other.shove(-apart * overlap * (1.0 - share), player);
        }
    }
}

fn spit(
    time: Res<Time>,
    level: Res<Level>,
    grains: Res<Grains>,
    player: Single<&Transform, With<Player>>,
    mut spitters: Query<(&Transform, &Enemy, &mut Spitter), Without<Asleep>>,
    mut commands: Commands,
) {
    let target = player.translation.truncate();
    for (transform, enemy, mut pause) in &mut spitters {
        let from = transform.translation.truncate();
        pause.0.tick(time.delta());
        let is_in_range = from.distance(target) <= SPIT_RANGE;
        if pause.0.is_finished()
            && is_in_range
            && can_be_spat_at(&level, target, from)
            && !grains.is_hidden_by_steam(from, target)
        {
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
        arena::Level,
        bolt::{Bolt, BoltPlugin},
        combat::CombatPlugin,
        obstacle::{self, Obstacle},
        player::{self, PlayerPlugin},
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

    fn walked_by_a_guard_at(at: Vec2, level: Level, is_hurt: bool) -> f32 {
        let (mut app, entity) = arena_with_enemy_at(at);
        app.insert_resource(level);
        app.world_mut().entity_mut(entity).insert(Asleep);
        if is_hurt {
            app.world_mut().trigger(Hit {
                entity,
                damage: 1.0,
            });
        }
        run_frames(&mut app, 10);
        let now = app.world().get::<Transform>(entity).unwrap().translation;
        now.truncate().distance(at)
    }

    #[test]
    fn a_guard_stands_until_it_sees_the_player_or_is_hurt() {
        let near = Vec2::new(300.0, 0.0);
        let far = Vec2::new(600.0, 0.0);
        let walled = Level::with_a_wall_from_100_to_160_open_around_y_250;
        assert!(walked_by_a_guard_at(near, Level::default(), false) > 30.0);
        assert_eq!(walked_by_a_guard_at(near, walled(), false), 0.0);
        assert!(walked_by_a_guard_at(near, walled(), true) > 30.0);
        assert_eq!(walked_by_a_guard_at(far, Level::default(), false), 0.0);
        assert!(walked_by_a_guard_at(far, Level::default(), true) > 30.0);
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
        assert_eq!(Kind::Boss.traits().radius, 4.0 * grunt.0);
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

    fn arena_with_crowd(crowd: &[(Kind, Vec2)]) -> (App, Vec<Entity>) {
        let mut app = playing((CombatPlugin, PlayerPlugin, EnemyPlugin));
        app.world_mut()
            .query_filtered::<&mut Health, With<Player>>()
            .single_mut(app.world_mut())
            .unwrap()
            .set_if_neq(Health::full(100_000.0));
        let entities = crowd
            .iter()
            .map(|&(kind, position)| {
                app.world_mut()
                    .spawn(enemy_of_kind(kind, GRUNT, 10.0, position))
                    .id()
            })
            .collect();
        (app, entities)
    }

    fn position(app: &App, entity: Entity) -> Vec2 {
        let transform = app.world().get::<Transform>(entity).unwrap();
        transform.translation.truncate()
    }

    fn assert_each_can_be_counted(app: &App, crowd: &[Entity]) {
        for (index, &a) in crowd.iter().enumerate() {
            for &b in &crowd[..index] {
                let [Radius(a_radius), Radius(b_radius)] =
                    [a, b].map(|entity| *app.world().get::<Radius>(entity).unwrap());
                let gap = position(app, a).distance(position(app, b));
                assert!(gap > 0.7 * (a_radius + b_radius), "only {gap} apart");
            }
        }
    }

    #[test]
    fn a_crowd_on_one_spot_spreads_until_each_enemy_can_be_counted() {
        let mut kinds = vec![Kind::Grunt; 20];
        kinds.extend([Kind::Runner; 10]);
        kinds.extend([Kind::Brute; 3]);
        let crowd: Vec<_> = kinds
            .into_iter()
            .map(|kind| (kind, Vec2::new(300.0, 0.0)))
            .collect();
        let (mut app, entities) = arena_with_crowd(&crowd);
        run_frames(&mut app, 100);
        assert_each_can_be_counted(&app, &entities);
    }

    #[test]
    fn a_crowd_still_reaches_the_player() {
        let crowd = [(Kind::Grunt, Vec2::new(100.0, 0.0)); 20];
        let (mut app, _) = arena_with_crowd(&crowd);
        let full = player_health(&mut app);
        run_frames(&mut app, 30);
        assert!(player_health(&mut app) < full);
    }

    #[test]
    fn a_runner_gives_way_to_a_brute() {
        let brute_at = Vec2::ZERO;
        let runner_at = Vec2::new(20.0, 0.0);
        let (mut app, entities) =
            arena_with_crowd(&[(Kind::Brute, brute_at), (Kind::Runner, runner_at)]);
        run_frames(&mut app, 1);
        let brute_moved = position(&app, entities[0]).distance(brute_at);
        let runner_moved = position(&app, entities[1]).distance(runner_at);
        assert!(
            runner_moved > 10.0 * brute_moved,
            "the runner moved {runner_moved} and the brute {brute_moved}"
        );
    }

    #[test]
    fn a_crowd_at_the_edge_stays_inside_the_arena() {
        let corner = Level::default().clamp(Vec2::splat(1e6), 0.0);
        let (mut app, entities) = arena_with_crowd(&[(Kind::Grunt, corner); 20]);
        for _ in 0..10 {
            run_frames(&mut app, 1);
            for &entity in &entities {
                let at = position(&app, entity);
                assert!(
                    Level::default().has_room(at, Kind::Grunt.traits().radius),
                    "{at} is outside"
                );
            }
        }
    }

    #[test]
    fn spitters_spread_along_their_distance_and_all_of_them_spit() {
        let crowd = [(Kind::Spitter, Vec2::new(300.0, 0.0)); 8];
        let (mut app, entities) = arena_with_crowd(&crowd);
        run_frames(&mut app, 100);
        assert_each_can_be_counted(&app, &entities);
        for &entity in &entities {
            let distance = position(&app, entity).length();
            assert!(
                (SPITTER_DISTANCE - 0.01..=SPIT_RANGE).contains(&distance),
                "{distance} from the player"
            );
        }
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

    fn place(app: &App, entity: Entity) -> Vec2 {
        let transform = app.world().get::<Transform>(entity).unwrap();
        transform.translation.truncate()
    }

    #[test]
    fn every_kind_finds_its_way_to_the_player_through_the_opening() {
        for kind in [Kind::Grunt, Kind::Runner, Kind::Brute, Kind::Spitter] {
            let (mut app, entity) = arena_with(kind, Vec2::new(220.0, -60.0));
            app.insert_resource(Level::with_a_wall_from_100_to_160_open_around_y_250());
            let radius = kind.traits().radius;
            let mut frames = 0;
            while !has_arrived(&app, entity, kind) {
                run_frames(&mut app, 1);
                let level = app.world().resource::<Level>();
                assert!(level.has_room(place(&app, entity), radius), "{kind:?}");
                frames += 1;
                assert!(frames < 400, "{kind:?} is stuck at {}", place(&app, entity));
            }
        }
    }

    fn has_arrived(app: &App, entity: Entity, kind: Kind) -> bool {
        let at = place(app, entity);
        let level = app.world().resource::<Level>();
        match kind {
            Kind::Spitter => can_be_spat_at(level, Vec2::ZERO, at),
            _ => at.length() <= kind.traits().radius + player::RADIUS,
        }
    }

    #[test]
    fn a_crowd_reaches_the_player_through_a_maze_without_entering_the_rock() {
        for seed in 0..4 {
            let mut app = playing((CombatPlugin, PlayerPlugin, EnemyPlugin));
            let level = Level::with_maze(seed);
            let fast = Enemy {
                speed: 200.0,
                damage: 0.0,
            };
            let crowd: Vec<(Entity, f32)> = (0..40)
                .map(|index| {
                    let kind = [Kind::Grunt, Kind::Runner, Kind::Brute][index % 3];
                    let wide = Vec2::from_angle(index as f32 * GOLDEN_ANGLE) * 900.0;
                    let at = level.clamp(wide, kind.traits().radius);
                    let enemy = enemy_of_kind(kind, fast, 10.0, at);
                    (app.world_mut().spawn(enemy).id(), kind.traits().radius)
                })
                .collect();
            app.insert_resource(level);
            for _ in 0..600 {
                run_frames(&mut app, 1);
                let level = app.world().resource::<Level>();
                for &(enemy, radius) in &crowd {
                    let at = place(&app, enemy);
                    assert!(level.has_room(at, radius), "seed {seed}: {at}");
                }
            }
            for &(enemy, _) in &crowd {
                let at = place(&app, enemy);
                assert!(at.length() < 260.0, "seed {seed}: one is left at {at}");
            }
        }
    }

    fn a_rock_at(at: Vec2) -> Level {
        Level::with_obstacles(vec![Obstacle {
            kind: obstacle::Kind::Rock,
            at,
            radius: 40.0,
        }])
    }

    #[test]
    fn a_crowd_comes_around_both_sides_of_a_rock_to_a_player_behind_it() {
        let rock = Vec2::new(60.0, 0.0);
        for kind in [Kind::Grunt, Kind::Runner, Kind::Brute] {
            let crowd: Vec<(Kind, Vec2)> = (0..12)
                .map(|index| {
                    let row = Vec2::new((index / 4) as f32, (index % 4) as f32 - 1.5);
                    (kind, Vec2::new(300.0, 0.0) + row * 50.0)
                })
                .collect();
            let (mut app, entities) = arena_with_crowd(&crowd);
            app.insert_resource(a_rock_at(rock));
            let radius = kind.traits().radius;
            let (mut above, mut below) = (0, 0);
            let mut before: Vec<Vec2> = crowd.iter().map(|(_, at)| *at).collect();
            for _ in 0..150 {
                run_frames(&mut app, 1);
                let level = app.world().resource::<Level>();
                for (&entity, before) in entities.iter().zip(&mut before) {
                    let at = place(&app, entity);
                    assert!(level.has_room(at, radius), "{kind:?} at {at}");
                    if before.x > rock.x && at.x <= rock.x {
                        above += usize::from(at.y > 0.0);
                        below += usize::from(at.y < 0.0);
                    }
                    *before = at;
                }
            }
            assert!(above >= 3 && below >= 3, "{kind:?}: {above} and {below}");
            let full = Health::full(100_000.0).current;
            assert!(player_health(&mut app) < full, "{kind:?}");
        }
    }

    fn stand_player_at(app: &mut App, at: Vec2) {
        app.world_mut()
            .query_filtered::<&mut Transform, With<Player>>()
            .single_mut(app.world_mut())
            .unwrap()
            .translation = at.extend(0.0);
    }

    #[test]
    fn a_single_enemy_reaches_a_player_who_stands_close_to_an_obstacle() {
        let mut halted = Vec::new();
        for (obstacle, radius) in [
            (obstacle::Kind::DeadTree, 14.0),
            (obstacle::Kind::DeadTree, 18.0),
            (obstacle::Kind::Rock, 28.0),
            (obstacle::Kind::Rock, 45.0),
        ] {
            for kind in [Kind::Runner, Kind::Grunt, Kind::Brute] {
                for turn in 0..40 {
                    let at = Vec2::from_angle(turn as f32 * 1.7) * 25.0;
                    let aside = Vec2::from_angle(turn as f32 * GOLDEN_ANGLE);
                    let gap = [0.0, 7.0, 15.0][turn % 3];
                    let player = at + aside * (radius + player::RADIUS + gap);
                    let (mut app, entities) = arena_with_crowd(&[(kind, at - aside * 220.0)]);
                    app.insert_resource(Level::with_obstacles(vec![Obstacle {
                        kind: obstacle,
                        at,
                        radius,
                    }]));
                    stand_player_at(&mut app, player + aside * 12.0);
                    run_frames(&mut app, 1);
                    stand_player_at(&mut app, player);
                    run_frames(&mut app, 130);
                    let left = place(&app, entities[0]).distance(player);
                    if left > kind.traits().radius + player::RADIUS + 0.5 {
                        halted.push((obstacle, kind, turn, left));
                    }
                }
            }
        }
        assert!(halted.is_empty(), "{} halted: {halted:?}", halted.len());
    }

    #[test]
    fn a_spitter_does_not_spit_at_a_player_behind_a_rock_and_walks_until_it_can() {
        let (mut app, entity) = arena_with(Kind::Spitter, Vec2::new(240.0, 0.0));
        app.add_plugins(BoltPlugin);
        app.insert_resource(a_rock_at(Vec2::new(70.0, 0.0)));
        run_frames(&mut app, 21);
        assert_eq!(count::<Bolt>(&mut app), 0);
        run_frames(&mut app, 100);
        let level = app.world().resource::<Level>();
        assert!(can_be_spat_at(level, Vec2::ZERO, place(&app, entity)));
    }

    #[test]
    fn a_spitter_behind_a_wall_does_not_spit() {
        for (wall, bolts) in [(true, 0), (false, 1)] {
            let mut app = playing((PlayerPlugin, EnemyPlugin, BoltPlugin));
            if wall {
                app.insert_resource(Level::with_a_wall_from_100_to_160_open_around_y_250());
            }
            let still = Enemy {
                speed: 0.0,
                damage: 1.0,
            };
            let at = Vec2::new(220.0, 0.0);
            app.world_mut()
                .spawn(enemy_of_kind(Kind::Spitter, still, 10.0, at));
            run_frames(&mut app, 22);
            assert_eq!(count::<Bolt>(&mut app), bolts);
        }
    }
}
