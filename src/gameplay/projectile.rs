//! Projectiles in flight, and what they do to the enemies and walls they meet.

use std::time::Duration;

use bevy::prelude::*;

use super::{
    Phase, Step,
    arena::Level,
    camera::battlefield,
    combat::{Hit, Radius, first_within, touching},
    enemy::{Enemy, WalkedFrom},
    light::Light,
    player::Player,
    spell::Shot,
};

const SHOT_SPACING: f32 = 14.0;
const DEPTH_OF_IMPACT: f32 = 0.99;
const TURN_PER_SECOND: f32 = 5.0;
const EXPLOSION_TIME: Duration = Duration::from_millis(200);
const COLOR: Color = Color::srgb(1.0, 0.9, 0.4);
const REACH: f32 = 90.0;
const REACH_PER_RADIUS: f32 = 10.0;
const EXPLOSION_GLOW: LinearRgba = LinearRgba::rgb(7.0, 2.4, 0.4);
const EXPLOSION_REACH_PER_BLAST: f32 = 5.0;

pub struct ProjectilePlugin;

impl Plugin for ProjectilePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                (fly, burn_out).in_set(Step::Move),
                (strike, meet_walls, leave_battlefield, home_in)
                    .chain()
                    .in_set(Step::Collide),
            ),
        );
    }
}

#[derive(Component, Clone)]
pub struct Projectile {
    pub velocity: Vec2,
    shot: Shot,
    done_with: Vec<Entity>,
    flown_from: Option<Vec2>,
}

impl Projectile {
    pub fn new(shot: Shot, direction: Vec2) -> Self {
        Self {
            velocity: direction * shot.speed,
            shot,
            done_with: Vec::new(),
            flown_from: None,
        }
    }

    /// Whether a hit makes it go off instead of hurting only the body it struck.
    pub fn explodes(&self) -> bool {
        self.shot.blast > 0.0
    }

    fn carry_on(&mut self, impact: &Impact) -> Course {
        if let Some(enemy) = impact.enemy
            && self.shot.pierces > 0
        {
            self.shot.pierces -= 1;
            self.done_with.push(enemy);
            return Course::Through;
        }
        if self.shot.bounces == 0 {
            return Course::Spent;
        }
        self.shot.bounces -= 1;
        self.done_with = impact.enemy.into_iter().collect();
        if self.velocity.dot(impact.normal) < 0.0 {
            self.velocity = self.velocity.reflect(impact.normal);
        }
        Course::Back
    }

    fn turn_towards(&mut self, offset: Vec2, seconds: f32) {
        let distance = offset.length();
        if distance < f32::EPSILON {
            return;
        }
        let angle = self.velocity.angle_to(offset);
        let arc_through_target = 2.0 * self.velocity.length() * angle.sin().abs() / distance;
        let most = TURN_PER_SECOND.max(arc_through_target) * seconds;
        self.velocity = Vec2::from_angle(angle.clamp(-most, most)).rotate(self.velocity);
    }
}

/// A shot going off. Exists before the first body it hits is told so, and shortly
/// after.
#[derive(Component)]
pub struct Explosion {
    /// How far it reaches from its centre.
    pub blast: f32,
    left: Timer,
}

impl Explosion {
    /// How much of it is over, from zero when it goes off to one.
    pub fn burnt(&self) -> f32 {
        self.left.fraction()
    }
}

/// A complete projectile to spawn at `position`, lasting until it is spent on an enemy
/// or a wall, leaves the [`battlefield`], or the fight ends.
pub fn projectile(projectile: Projectile, position: Vec2) -> impl Bundle {
    let radius = projectile.shot.radius;
    (
        DespawnOnExit(Phase::Fighting),
        projectile,
        Radius(radius),
        Sprite::from_color(COLOR, Vec2::splat(2.0 * radius)),
        Light::steady(COLOR, REACH + REACH_PER_RADIUS * radius),
        Transform::from_translation(position.extend(1.0)),
    )
}

/// Sends `shots` off side by side, centred on `from`, closer together where a wall is
/// near. `direction` has to be a unit vector.
pub fn release(
    shots: Vec<Shot>,
    from: Vec2,
    direction: Vec2,
    level: &Level,
    commands: &mut Commands,
) {
    let count = shots.len();
    for (index, shot) in shots.into_iter().enumerate() {
        let beside = from + direction.perp() * abreast(index, count);
        commands.spawn(projectile(
            Projectile::new(shot, direction),
            level.walk(from, beside, 0.0),
        ));
    }
}

fn abreast(index: usize, count: usize) -> f32 {
    (index as f32 - (count as f32 - 1.0) / 2.0) * SHOT_SPACING
}

fn explosion(blast: f32, position: Vec2) -> impl Bundle {
    (
        DespawnOnExit(Phase::Fighting),
        Explosion {
            blast,
            left: Timer::new(EXPLOSION_TIME, TimerMode::Once),
        },
        Sprite::from_color(Color::srgba(1.0, 0.5, 0.2, 0.5), Vec2::splat(2.0 * blast)),
        Light::steady(EXPLOSION_GLOW, EXPLOSION_REACH_PER_BLAST * blast),
        Transform::from_translation(position.extend(0.5)),
    )
}

fn fly(
    time: Res<Time>,
    level: Res<Level>,
    mut projectiles: Query<(&mut Transform, &mut Projectile)>,
) {
    for (mut transform, mut projectile) in &mut projectiles {
        let from = transform.translation.truncate();
        projectile.flown_from = Some(from);
        let to = from + projectile.velocity * time.delta_secs();
        let at = level.wall_between(from, to).unwrap_or(to);
        transform.translation = at.extend(transform.translation.z);
    }
}

fn burn_out(
    time: Res<Time>,
    mut explosions: Query<(Entity, &mut Explosion, &mut Light)>,
    mut commands: Commands,
) {
    for (entity, mut explosion, mut light) in &mut explosions {
        if explosion.left.tick(time.delta()).is_finished() {
            commands.entity(entity).despawn();
        }
        light.color = EXPLOSION_GLOW * explosion.left.fraction_remaining();
    }
}

type Enemies<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Transform,
        &'static Radius,
        &'static WalkedFrom,
    ),
    (With<Enemy>, Without<Projectile>),
>;

struct Impact {
    enemy: Option<Entity>,
    at: Vec2,
    normal: Vec2,
}

#[derive(PartialEq)]
enum Course {
    Through,
    Back,
    Spent,
}

fn strike(
    mut projectiles: Query<(Entity, &mut Transform, &Radius, &mut Projectile), Without<Enemy>>,
    enemies: Enemies,
    level: Res<Level>,
    mut commands: Commands,
) {
    for (entity, mut transform, radius, mut projectile) in &mut projectiles {
        while let Some(impact) = first_impact(&projectile, &transform, *radius, &enemies) {
            let course = land(&mut projectile, &impact, &enemies, &level, &mut commands);
            if course == Course::Through {
                continue;
            }
            transform.translation = impact.at.extend(transform.translation.z);
            if course == Course::Spent {
                commands.entity(entity).despawn();
            }
            break;
        }
    }
}

fn first_impact(
    projectile: &Projectile,
    transform: &Transform,
    radius: Radius,
    enemies: &Enemies,
) -> Option<Impact> {
    let now = transform.translation.truncate();
    enemies
        .iter()
        .filter(|(enemy, ..)| !projectile.done_with.contains(enemy))
        .filter_map(|(enemy, enemy_at, enemy_radius, walked_from)| {
            let enemy_at = enemy_at.translation.truncate();
            let to = now - enemy_at;
            let from = projectile
                .flown_from
                .map_or(to, |flown_from| flown_from - walked_from.0);
            let part = first_within(radius.0 + enemy_radius.0, from, to)?;
            let offset = from.lerp(to, part);
            let impact = Impact {
                enemy: Some(enemy),
                at: enemy_at + offset * DEPTH_OF_IMPACT,
                normal: offset.normalize_or(-projectile.velocity.normalize_or_zero()),
            };
            Some((part, impact))
        })
        .min_by(|(a, _), (b, _)| a.total_cmp(b))
        .map(|(_, impact)| impact)
}

fn land(
    projectile: &mut Projectile,
    impact: &Impact,
    enemies: &Enemies,
    level: &Level,
    commands: &mut Commands,
) -> Course {
    let Shot { damage, blast, .. } = projectile.shot;
    if projectile.explodes() {
        commands.spawn(explosion(blast, impact.at));
        let centre = Transform::from_translation(impact.at.extend(0.0));
        for (entity, enemy_at, enemy_radius, _) in enemies {
            let is_open = level.has_free_line(impact.at, enemy_at.translation.truncate(), 0.0);
            if is_open && touching(&centre, Radius(blast), enemy_at, *enemy_radius) {
                commands.trigger(Hit { entity, damage });
            }
        }
    } else if let Some(entity) = impact.enemy {
        commands.trigger(Hit { entity, damage });
    }

    let direction = match impact.enemy {
        Some(_) => projectile.velocity,
        None => projectile.velocity.reflect(impact.normal),
    }
    .normalize_or(Vec2::X);
    let (explosive, flying): (Vec<Shot>, Vec<Shot>) = projectile
        .shot
        .on_hit
        .iter()
        .cloned()
        .partition(|shot| shot.blast > 0.0);
    release(flying, impact.at, direction, level, commands);
    for shot in explosive {
        let mut bomb = Projectile::new(shot, direction);
        if land(&mut bomb, impact, enemies, level, commands) != Course::Spent {
            commands.spawn(self::projectile(bomb, impact.at));
        }
    }
    projectile.carry_on(impact)
}

fn meet_walls(
    mut projectiles: Query<(Entity, &mut Transform, &mut Projectile)>,
    enemies: Enemies,
    level: Res<Level>,
    mut commands: Commands,
) {
    for (entity, mut transform, mut projectile) in &mut projectiles {
        let position = transform.translation.truncate();
        let inside = level.clamp(position, 0.0);
        if inside == position {
            continue;
        }
        let impact = Impact {
            enemy: None,
            at: inside,
            normal: (inside - position).normalize_or_zero(),
        };
        if land(&mut projectile, &impact, &enemies, &level, &mut commands) == Course::Spent {
            commands.entity(entity).despawn();
        } else {
            transform.translation = inside.extend(transform.translation.z);
        }
    }
}

fn leave_battlefield(
    player: Single<&Transform, With<Player>>,
    projectiles: Query<(Entity, &Transform), With<Projectile>>,
    mut commands: Commands,
) {
    let battlefield = battlefield(player.translation.truncate());
    for (entity, transform) in &projectiles {
        if !battlefield.contains(transform.translation.truncate()) {
            commands.entity(entity).despawn();
        }
    }
}

fn home_in(
    time: Res<Time>,
    level: Res<Level>,
    mut projectiles: Query<(&Transform, &mut Projectile)>,
    enemies: Enemies,
) {
    for (transform, mut projectile) in &mut projectiles {
        if !projectile.shot.homing {
            continue;
        }
        let at = transform.translation.truncate();
        let targets = enemies
            .iter()
            .filter(|(enemy, ..)| !projectile.done_with.contains(enemy))
            .map(|(_, enemy_at, ..)| enemy_at.translation.truncate());
        if let Some(target) = level.nearest_in_sight(at, targets, 0.0) {
            projectile.turn_towards(target - at, time.delta_secs());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_4, PI};

    use super::*;
    use crate::gameplay::{
        combat::{CombatPlugin, Health},
        enemy::{EnemyPlugin, enemy},
        obstacle::{self, Obstacle},
        player::PlayerPlugin,
        testing::{count, playing, run_frames},
    };

    const STILL: Enemy = Enemy {
        speed: 0.0,
        damage: 0.0,
    };

    const PLAIN: Shot = Shot {
        speed: 500.0,
        damage: 4.0,
        radius: 4.0,
        blast: 0.0,
        pierces: 0,
        bounces: 0,
        homing: false,
        on_hit: Vec::new(),
    };

    fn launch(app: &mut App, shot: Shot, direction: Vec2) {
        app.world_mut()
            .spawn(projectile(Projectile::new(shot, direction), Vec2::ZERO));
    }

    fn enemy_at(app: &mut App, health: f32, x: f32) -> Entity {
        app.world_mut()
            .spawn(enemy(STILL, health, Vec2::new(x, 0.0)))
            .id()
    }

    fn health(app: &App, entity: Entity) -> f32 {
        app.world().get::<Health>(entity).unwrap().current
    }

    fn velocity(app: &mut App) -> Vec2 {
        app.world_mut()
            .query::<&Projectile>()
            .single(app.world())
            .unwrap()
            .velocity
    }

    #[test]
    fn a_projectile_hurts_one_enemy_and_is_spent() {
        let mut app = playing((CombatPlugin, ProjectilePlugin));
        for _ in 0..2 {
            app.world_mut()
                .spawn(enemy(STILL, 10.0, Vec2::new(50.0, 0.0)));
        }
        launch(&mut app, PLAIN, Vec2::X);
        run_frames(&mut app, 2);
        let mut health: Vec<f32> = app
            .world_mut()
            .query::<&Health>()
            .iter(app.world())
            .map(|health| health.current)
            .collect();
        health.sort_by(f32::total_cmp);
        assert_eq!(health, [6.0, 10.0]);
        assert_eq!(count::<Projectile>(&mut app), 0);
    }

    #[test]
    fn of_two_enemies_in_its_way_a_projectile_hits_the_nearer_one() {
        for (places, left) in [([30.0, 60.0], [6.0, 10.0]), ([60.0, 30.0], [10.0, 6.0])] {
            let mut app = playing((CombatPlugin, ProjectilePlugin));
            let enemies = places.map(|x| enemy_at(&mut app, 10.0, x));
            launch(&mut app, PLAIN, Vec2::X);
            run_frames(&mut app, 2);
            assert_eq!(enemies.map(|enemy| health(&app, enemy)), left);
        }
    }

    #[test]
    fn a_projectile_bounces_back_off_an_enemy_it_would_have_flown_past() {
        let mut app = playing((CombatPlugin, ProjectilePlugin));
        let struck = enemy_at(&mut app, 10.0, 100.0);
        let bouncy = Shot {
            speed: 2000.0,
            bounces: 1,
            ..PLAIN
        };
        launch(&mut app, bouncy, Vec2::X);
        run_frames(&mut app, 1);
        assert_eq!(health(&app, struck), 6.0);
        assert_eq!(velocity(&mut app), Vec2::new(-2000.0, 0.0));
    }

    #[test]
    fn a_projectile_that_misses_is_gone_past_the_edge() {
        let mut app = playing(ProjectilePlugin);
        let fast = Shot {
            speed: 3000.0,
            ..PLAIN
        };
        launch(&mut app, fast, Vec2::Y);
        run_frames(&mut app, 3);
        assert_eq!(count::<Projectile>(&mut app), 1);
        run_frames(&mut app, 1);
        assert_eq!(count::<Projectile>(&mut app), 0);
    }

    #[test]
    fn a_projectile_that_misses_is_gone_soon_after_it_left_the_picture() {
        let mut app = playing((PlayerPlugin, ProjectilePlugin));
        launch(&mut app, PLAIN, Vec2::X);
        run_frames(&mut app, 12);
        assert_eq!(count::<Projectile>(&mut app), 1);
        run_frames(&mut app, 4);
        assert_eq!(count::<Projectile>(&mut app), 0);
    }

    #[test]
    fn a_blast_hurts_every_enemy_in_reach_once_and_burns_out() {
        let mut app = playing((CombatPlugin, ProjectilePlugin));
        let [struck, near, far] = [50.0, 100.0, 200.0].map(|x| enemy_at(&mut app, 10.0, x));
        let bomb = Shot {
            blast: 60.0,
            ..PLAIN
        };
        launch(&mut app, bomb, Vec2::X);
        run_frames(&mut app, 1);
        assert_eq!(health(&app, struck), 6.0);
        assert_eq!(health(&app, near), 6.0);
        assert_eq!(health(&app, far), 10.0);
        assert_eq!(count::<Projectile>(&mut app), 0);
        assert_eq!(count::<Explosion>(&mut app), 1);
        run_frames(&mut app, 3);
        assert_eq!(count::<Explosion>(&mut app), 0);
        assert_eq!(health(&app, struck), 6.0);
    }

    #[test]
    fn a_projectile_lights_its_way() {
        let mut app = playing(ProjectilePlugin);
        launch(&mut app, PLAIN, Vec2::X);
        let (sprite, light) = app
            .world_mut()
            .query_filtered::<(&Sprite, &Light), With<Projectile>>()
            .single(app.world())
            .unwrap();
        assert_eq!(light.color, sprite.color.into());
        assert!(light.radius > PLAIN.radius);
    }

    #[test]
    fn an_explosion_lights_more_than_it_burns_and_fades() {
        let mut app = playing(ProjectilePlugin);
        app.world_mut().spawn(explosion(60.0, Vec2::ZERO));
        let glow = |app: &mut App| {
            let mut lights = app.world_mut().query_filtered::<&Light, With<Explosion>>();
            *lights.single(app.world()).unwrap()
        };
        let first = glow(&mut app);
        assert!(first.radius > 60.0);
        run_frames(&mut app, 1);
        let later = glow(&mut app);
        assert!(later.color.red < first.color.red);
        assert!(later.color.red > 0.0);
    }

    #[test]
    fn a_carried_bomb_explodes_at_the_impact_even_if_the_spark_kills() {
        let mut app = playing((CombatPlugin, EnemyPlugin, ProjectilePlugin));
        enemy_at(&mut app, 1.0, 50.0);
        let near = enemy_at(&mut app, 10.0, 100.0);
        let trigger = Shot {
            on_hit: vec![Shot {
                blast: 60.0,
                ..PLAIN
            }],
            ..PLAIN
        };
        launch(&mut app, trigger, Vec2::X);
        run_frames(&mut app, 1);
        assert_eq!(count::<Enemy>(&mut app), 1);
        assert_eq!(health(&app, near), 6.0);
        let blast_at = app
            .world_mut()
            .query_filtered::<&Transform, With<Explosion>>()
            .single(app.world())
            .unwrap()
            .translation
            .truncate();
        let edge = 50.0 - 12.0 - PLAIN.radius;
        assert!(blast_at.distance(Vec2::new(edge, 0.0)) < 0.5, "{blast_at}");
        assert_eq!(count::<Projectile>(&mut app), 0);
    }

    #[test]
    fn a_carried_spark_flies_on_from_the_impact() {
        let mut app = playing((CombatPlugin, EnemyPlugin, ProjectilePlugin));
        enemy_at(&mut app, 1.0, 50.0);
        let behind = enemy_at(&mut app, 10.0, 150.0);
        let trigger = Shot {
            on_hit: vec![PLAIN],
            ..PLAIN
        };
        launch(&mut app, trigger, Vec2::X);
        run_frames(&mut app, 1);
        assert_eq!(count::<Projectile>(&mut app), 1);
        run_frames(&mut app, 2);
        assert_eq!(health(&app, behind), 6.0);
    }

    #[test]
    fn a_bouncing_projectile_hurts_an_enemy_once_and_flies_back() {
        let mut app = playing((CombatPlugin, ProjectilePlugin));
        let struck = enemy_at(&mut app, 10.0, 60.0);
        let behind = enemy_at(&mut app, 10.0, -60.0);
        let bouncy = Shot {
            bounces: 1,
            ..PLAIN
        };
        launch(&mut app, bouncy, Vec2::X);
        run_frames(&mut app, 1);
        assert_eq!(health(&app, struck), 6.0);
        assert_eq!(velocity(&mut app), Vec2::new(-500.0, 0.0));
        run_frames(&mut app, 2);
        assert_eq!(health(&app, struck), 6.0);
        assert_eq!(health(&app, behind), 6.0);
        assert_eq!(count::<Projectile>(&mut app), 0);
    }

    #[test]
    fn a_bouncing_projectile_comes_back_from_the_edge_until_its_bounces_run_out() {
        let mut app = playing(ProjectilePlugin);
        let bouncy = Shot {
            speed: 3000.0,
            bounces: 1,
            ..PLAIN
        };
        launch(&mut app, bouncy, Vec2::Y);
        run_frames(&mut app, 4);
        assert_eq!(velocity(&mut app), Vec2::new(0.0, -3000.0));
        run_frames(&mut app, 6);
        assert_eq!(count::<Projectile>(&mut app), 1);
        run_frames(&mut app, 1);
        assert_eq!(count::<Projectile>(&mut app), 0);
    }

    fn walled() -> App {
        let mut app = playing((CombatPlugin, ProjectilePlugin));
        app.insert_resource(Level::with_a_wall_from_100_to_160_open_around_y_250());
        app
    }

    #[test]
    fn a_projectile_flies_through_an_opening_but_not_through_a_wall() {
        for speed in [300.0, 600.0, 5000.0] {
            for (y, left) in [(0.0, 10.0), (250.0, 6.0)] {
                let mut app = walled();
                let target = app
                    .world_mut()
                    .spawn(enemy(STILL, 10.0, Vec2::new(220.0, y)))
                    .id();
                let shot = Shot { speed, ..PLAIN };
                app.world_mut()
                    .spawn(projectile(Projectile::new(shot, Vec2::X), Vec2::Y * y));
                run_frames(&mut app, 8);
                assert_eq!(health(&app, target), left, "at {y} with {speed}");
                assert_eq!(count::<Projectile>(&mut app), 0);
            }
        }
    }

    #[test]
    fn a_bomb_goes_off_at_a_wall_and_hurts_nobody_behind_it() {
        let bomb = Shot {
            blast: 100.0,
            ..PLAIN
        };
        let trigger = Shot {
            on_hit: vec![bomb.clone()],
            ..PLAIN
        };
        for shot in [bomb, trigger] {
            let mut app = walled();
            let behind = enemy_at(&mut app, 10.0, 172.0);
            let before = app
                .world_mut()
                .spawn(enemy(STILL, 10.0, Vec2::new(60.0, 50.0)))
                .id();
            launch(&mut app, shot, Vec2::X);
            run_frames(&mut app, 3);
            assert_eq!(count::<Explosion>(&mut app), 1);
            assert_eq!(health(&app, before), 6.0);
            assert_eq!(health(&app, behind), 10.0);
        }
    }

    #[test]
    fn a_shot_carried_to_a_wall_flies_back_from_it() {
        let mut app = walled();
        let trigger = Shot {
            on_hit: vec![PLAIN],
            ..PLAIN
        };
        launch(&mut app, trigger, Vec2::X);
        run_frames(&mut app, 3);
        assert!(velocity(&mut app).distance(Vec2::new(-500.0, 0.0)) < 1.0);
    }

    #[test]
    fn a_bouncing_projectile_ricochets_off_a_wall() {
        let mut app = walled();
        let bouncy = Shot {
            bounces: 1,
            ..PLAIN
        };
        launch(&mut app, bouncy, Vec2::new(0.8, 0.6));
        run_frames(&mut app, 3);
        assert!(velocity(&mut app).distance(Vec2::new(-400.0, 300.0)) < 1.0);
    }

    fn with_a_rock_at(at: Vec2) -> App {
        let mut app = playing((CombatPlugin, ProjectilePlugin));
        app.insert_resource(Level::with_obstacles(vec![Obstacle {
            kind: obstacle::Kind::Rock,
            at,
            radius: 40.0,
        }]));
        app
    }

    #[test]
    fn a_rock_stops_a_projectile_at_any_speed() {
        for speed in [300.0, 600.0, 5000.0] {
            let mut app = with_a_rock_at(Vec2::new(120.0, 0.0));
            let behind = enemy_at(&mut app, 10.0, 200.0);
            launch(&mut app, Shot { speed, ..PLAIN }, Vec2::X);
            run_frames(&mut app, 8);
            assert_eq!(health(&app, behind), 10.0, "with {speed}");
            assert_eq!(count::<Projectile>(&mut app), 0);
        }
    }

    #[test]
    fn a_bouncing_projectile_ricochets_off_the_round_side_of_a_rock() {
        let aside = 40.0 * FRAC_PI_4.sin();
        let mut app = with_a_rock_at(Vec2::new(120.0, -aside));
        let bouncy = Shot {
            bounces: 1,
            ..PLAIN
        };
        launch(&mut app, bouncy, Vec2::X);
        run_frames(&mut app, 3);
        let flies = velocity(&mut app);
        assert!(flies.y > 450.0, "{flies}");
    }

    #[test]
    fn a_bomb_goes_off_at_a_rock_and_hurts_nobody_behind_it() {
        let mut app = with_a_rock_at(Vec2::new(120.0, 0.0));
        let behind = enemy_at(&mut app, 10.0, 173.0);
        let before = app
            .world_mut()
            .spawn(enemy(STILL, 10.0, Vec2::new(60.0, 50.0)))
            .id();
        let bomb = Shot {
            blast: 100.0,
            ..PLAIN
        };
        launch(&mut app, bomb, Vec2::X);
        run_frames(&mut app, 3);
        assert_eq!(count::<Explosion>(&mut app), 1);
        assert_eq!(health(&app, before), 6.0);
        assert_eq!(health(&app, behind), 10.0);
    }

    #[test]
    fn a_piercing_projectile_hurts_each_enemy_in_its_way_once_and_the_last_one_stops_it() {
        for speed in [100.0, 500.0, 2000.0] {
            let mut app = playing((CombatPlugin, ProjectilePlugin));
            let enemies = [160.0, 40.0, 70.0, 130.0, 100.0].map(|x| enemy_at(&mut app, 10.0, x));
            let piercing = Shot {
                speed,
                pierces: 3,
                ..PLAIN
            };
            launch(&mut app, piercing, Vec2::X);
            run_frames(&mut app, 16);
            assert_eq!(
                enemies.map(|enemy| health(&app, enemy)),
                [10.0, 6.0, 6.0, 6.0, 6.0],
                "at {speed}"
            );
            assert_eq!(count::<Projectile>(&mut app), 0);
        }
    }

    #[test]
    fn a_piercing_projectile_bounces_only_after_its_last_pierce() {
        let mut app = playing((CombatPlugin, ProjectilePlugin));
        let [first, second] = [60.0, 110.0].map(|x| enemy_at(&mut app, 20.0, x));
        let shot = Shot {
            pierces: 1,
            bounces: 1,
            ..PLAIN
        };
        launch(&mut app, shot, Vec2::X);
        run_frames(&mut app, 6);
        assert_eq!(health(&app, first), 12.0);
        assert_eq!(health(&app, second), 16.0);
        assert_eq!(count::<Projectile>(&mut app), 0);
    }

    #[test]
    fn a_piercing_projectile_is_spent_on_a_wall() {
        let mut app = walled();
        let piercing = Shot {
            pierces: 3,
            ..PLAIN
        };
        launch(&mut app, piercing, Vec2::X);
        run_frames(&mut app, 3);
        assert_eq!(count::<Projectile>(&mut app), 0);
    }

    #[test]
    fn a_homing_projectile_reaches_an_enemy_in_any_direction() {
        for speed in [250.0, 600.0] {
            for distance in [30.0, 60.0, 120.0, 300.0] {
                for eighth in 0..8 {
                    let mut app = playing((CombatPlugin, ProjectilePlugin));
                    let at = Vec2::from_angle(eighth as f32 * PI / 4.0) * distance;
                    let target = app.world_mut().spawn(enemy(STILL, 10.0, at)).id();
                    let homing = Shot {
                        speed,
                        homing: true,
                        ..PLAIN
                    };
                    launch(&mut app, homing, Vec2::X);
                    run_frames(&mut app, 40);
                    assert_eq!(health(&app, target), 6.0, "{at} with {speed}");
                }
            }
        }
    }

    #[test]
    fn a_homing_projectile_curves_from_the_enemy_it_bounced_off_to_the_next() {
        let mut app = playing((CombatPlugin, ProjectilePlugin));
        let struck = enemy_at(&mut app, 10.0, 100.0);
        let next = app
            .world_mut()
            .spawn(enemy(STILL, 10.0, Vec2::new(60.0, 160.0)))
            .id();
        let shot = Shot {
            bounces: 1,
            homing: true,
            ..PLAIN
        };
        launch(&mut app, shot, Vec2::X);
        run_frames(&mut app, 20);
        assert_eq!(health(&app, struck), 6.0);
        assert_eq!(health(&app, next), 6.0);
        assert_eq!(count::<Projectile>(&mut app), 0);
    }

    #[test]
    fn a_homing_projectile_ignores_an_enemy_behind_a_wall() {
        let mut app = walled();
        enemy_at(&mut app, 10.0, 220.0);
        let homing = Shot {
            homing: true,
            ..PLAIN
        };
        launch(&mut app, homing, Vec2::Y);
        run_frames(&mut app, 2);
        assert_eq!(velocity(&mut app), Vec2::new(0.0, 500.0));
    }
}
