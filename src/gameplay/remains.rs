//! What a fight leaves on the ground: traces of the killed and of explosions. Changes
//! nothing about how a fight goes.

use std::{f32::consts::TAU, time::Duration};

use bevy::{
    asset::{embedded_asset, load_embedded_asset},
    prelude::*,
};

use super::{
    Phase, Step,
    combat::{Killed, Radius, touching},
    enemy::Enemy,
    projectile::{Explosion, Projectile},
};

const MOST_REMAINS: usize = 120;
const FADE_TIME: Duration = Duration::from_secs(2);

const SCORCH_Z: f32 = -9.0;
const STAIN_Z: f32 = -8.0;
const ONE_ABOVE_THE_OTHER: f32 = 0.0005;
const LAYERS: u32 = 1000;

const STAIN_TEXELS: f32 = 128.0;
const STAIN_VARIANTS: u32 = 4;
const STAIN_SIZE_PER_RADIUS: f32 = 7.5;
const ROUND_ROW: f32 = 0.0;
const SPREAD_ROW: f32 = 1.0;

const SCORCH_TEXELS: f32 = 192.0;
const SCORCH_VARIANTS: u32 = 2;

const GOLDEN: f32 = 0.618_034;

/// Stains the ground where an enemy is killed and scorches it where a shot explodes,
/// until the fight ends. Only so many remains lie there at once: the oldest fade to
/// make room. Needs the asset server.
pub struct RemainsPlugin;

impl Plugin for RemainsPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "remains/stain.png");
        embedded_asset!(app, "remains/scorch.png");
        app.init_resource::<Pictures>()
            .init_resource::<Laid>()
            .add_observer(leave_stain)
            .add_observer(leave_scorch)
            .add_systems(Update, (retire_oldest, fade).chain().in_set(Step::Move));
    }
}

#[derive(Resource)]
struct Pictures {
    stain: Handle<Image>,
    scorch: Handle<Image>,
}

impl FromWorld for Pictures {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        Self {
            stain: load_embedded_asset!(assets, "remains/stain.png"),
            scorch: load_embedded_asset!(assets, "remains/scorch.png"),
        }
    }
}

#[derive(Resource, Default)]
struct Laid(u32);

impl Laid {
    fn next(&mut self) -> u32 {
        self.0 += 1;
        self.0
    }
}

#[derive(Component)]
struct Remains {
    number: u32,
}

#[derive(Component)]
struct Fading(Timer);

fn leave_stain(
    killed: On<Killed>,
    enemies: Query<(&Transform, &Radius), With<Enemy>>,
    projectiles: Query<(&Transform, &Radius), With<Projectile>>,
    explosions: Query<(&Transform, &Explosion)>,
    pictures: Res<Pictures>,
    mut laid: ResMut<Laid>,
    mut commands: Commands,
) {
    let Ok((body, radius)) = enemies.get(killed.entity) else {
        return;
    };
    let blasts = explosions
        .iter()
        .map(|(at, explosion)| (at, Radius(explosion.blast)));
    let push = push_from(
        projectiles.iter().map(|(at, size)| (at, *size)),
        body,
        *radius,
    )
    .or_else(|| push_from(blasts, body, *radius));

    let number = laid.next();
    let (row, angle) = match push {
        Some(push) => (SPREAD_ROW, push.to_angle()),
        None => (ROUND_ROW, any_angle(number)),
    };
    commands.spawn(remains(
        number,
        Sprite {
            image: pictures.stain.clone(),
            rect: Some(frame(number % STAIN_VARIANTS, row, STAIN_TEXELS)),
            custom_size: Some(Vec2::splat(STAIN_SIZE_PER_RADIUS * radius.0)),
            ..default()
        },
        body.translation.truncate(),
        STAIN_Z,
        angle,
    ));
}

fn leave_scorch(
    added: On<Add<Explosion>>,
    explosions: Query<(&Transform, &Explosion)>,
    pictures: Res<Pictures>,
    mut laid: ResMut<Laid>,
    mut commands: Commands,
) {
    let Ok((at, explosion)) = explosions.get(added.entity) else {
        return;
    };
    let number = laid.next();
    commands.spawn(remains(
        number,
        Sprite {
            image: pictures.scorch.clone(),
            rect: Some(frame(number % SCORCH_VARIANTS, 0.0, SCORCH_TEXELS)),
            custom_size: Some(Vec2::splat(2.0 * explosion.blast)),
            ..default()
        },
        at.translation.truncate(),
        SCORCH_Z,
        any_angle(number),
    ));
}

fn push_from<'a>(
    sources: impl Iterator<Item = (&'a Transform, Radius)>,
    body: &Transform,
    radius: Radius,
) -> Option<Vec2> {
    sources
        .filter(|(at, size)| touching(at, *size, body, radius))
        .map(|(at, _)| (body.translation - at.translation).truncate())
        .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
        .and_then(Vec2::try_normalize)
}

fn remains(number: u32, sprite: Sprite, at: Vec2, z: f32, angle: f32) -> impl Bundle {
    let layer = (number % LAYERS) as f32 * ONE_ABOVE_THE_OTHER;
    (
        DespawnOnExit(Phase::Fighting),
        Remains { number },
        sprite,
        Transform::from_translation(at.extend(z + layer))
            .with_rotation(Quat::from_rotation_z(angle)),
    )
}

fn any_angle(number: u32) -> f32 {
    (number as f32 * GOLDEN).fract() * TAU
}

fn frame(column: u32, row: f32, texels: f32) -> Rect {
    let corner = Vec2::new(column as f32, row) * texels;
    Rect::from_corners(corner, corner + texels)
}

fn retire_oldest(lying: Query<(Entity, &Remains), Without<Fading>>, mut commands: Commands) {
    let excess = lying.iter().len().saturating_sub(MOST_REMAINS);
    if excess == 0 {
        return;
    }
    let mut oldest_first: Vec<_> = lying.iter().collect();
    oldest_first.sort_by_key(|(_, remains)| remains.number);
    for (entity, _) in &oldest_first[..excess] {
        commands
            .entity(*entity)
            .insert(Fading(Timer::new(FADE_TIME, TimerMode::Once)));
    }
}

fn fade(
    time: Res<Time>,
    mut fading: Query<(Entity, &mut Fading, &mut Sprite)>,
    mut commands: Commands,
) {
    for (entity, mut fading, mut sprite) in &mut fading {
        if fading.0.tick(time.delta()).is_finished() {
            commands.entity(entity).despawn();
        }
        sprite.color.set_alpha(fading.0.fraction_remaining());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        Pause,
        combat::{CombatPlugin, Hit},
        enemy::{EnemyPlugin, Kind, enemy_of_kind},
        projectile::{ProjectilePlugin, release},
        spell::{Spell, next_cast},
        testing::{FRAME, count, playing, run_frames},
    };

    const AT: Vec2 = Vec2::new(300.0, 100.0);
    const GOLD_Z: f32 = -1.0;
    const GROUND_Z: f32 = -10.0;

    fn fight() -> App {
        playing((
            AssetPlugin::default(),
            |app: &mut App| {
                app.init_asset::<Image>();
            },
            CombatPlugin,
            EnemyPlugin,
            ProjectilePlugin,
            RemainsPlugin,
        ))
    }

    fn enemy_at(app: &mut App, kind: Kind, position: Vec2) -> Entity {
        let still = Enemy {
            speed: 0.0,
            damage: 0.0,
        };
        app.world_mut()
            .spawn(enemy_of_kind(kind, still, 1.0, position))
            .id()
    }

    fn kill(app: &mut App, kind: Kind, position: Vec2) {
        let entity = enemy_at(app, kind, position);
        app.world_mut().trigger(Hit {
            entity,
            damage: f32::MAX,
        });
        app.world_mut().flush();
    }

    fn shoot(app: &mut App, spell: Spell, from: Vec2, direction: Vec2) {
        let cast = next_cast(&[Some(spell)], 0).unwrap();
        release(cast.shots, from, direction, &mut app.world_mut().commands());
        run_frames(app, 1);
    }

    fn lying(app: &mut App) -> Vec<(Transform, Sprite)> {
        let mut lying: Vec<_> = app
            .world_mut()
            .query::<(&Remains, &Transform, &Sprite)>()
            .iter(app.world())
            .map(|(remains, at, sprite)| (remains.number, *at, sprite.clone()))
            .collect();
        lying.sort_by_key(|(number, ..)| *number);
        lying
            .into_iter()
            .map(|(_, at, sprite)| (at, sprite))
            .collect()
    }

    fn stains(app: &mut App) -> Vec<(Transform, Sprite)> {
        let stain = app.world().resource::<Pictures>().stain.clone();
        let mut lying = lying(app);
        lying.retain(|(_, sprite)| sprite.image == stain);
        lying
    }

    fn row(sprite: &Sprite) -> f32 {
        sprite.rect.unwrap().min.y / STAIN_TEXELS
    }

    fn spread(at: &Transform) -> Vec2 {
        (at.rotation * Vec3::X).truncate()
    }

    fn enter<S: States + bevy::state::state::FreelyMutableState>(app: &mut App, state: S) {
        app.world_mut().resource_mut::<NextState<S>>().set(state);
        run_frames(app, 1);
    }

    #[test]
    fn a_killed_enemy_leaves_a_stain_where_it_died_and_larger_ones_a_larger_one() {
        let mut app = fight();
        for kind in [Kind::Runner, Kind::Grunt, Kind::Brute] {
            kill(&mut app, kind, AT);
        }
        let stains = stains(&mut app);
        let sizes: Vec<f32> = stains
            .iter()
            .map(|(_, sprite)| sprite.custom_size.unwrap().x)
            .collect();
        assert_eq!(sizes.len(), 3);
        assert!(sizes.is_sorted_by(|smaller, larger| smaller < larger));
        assert!(stains.iter().all(|(at, _)| at.translation.truncate() == AT));
    }

    #[test]
    fn an_enemy_that_is_only_hurt_leaves_nothing() {
        let mut app = fight();
        let entity = enemy_at(&mut app, Kind::Grunt, AT);
        app.world_mut().trigger(Hit {
            entity,
            damage: 0.5,
        });
        run_frames(&mut app, 1);
        assert_eq!(count::<Remains>(&mut app), 0);
    }

    #[test]
    fn a_stain_spreads_away_from_the_projectile_that_killed() {
        for direction in [Vec2::X, Vec2::NEG_Y, Vec2::new(-0.6, 0.8)] {
            let mut app = fight();
            enemy_at(&mut app, Kind::Grunt, AT);
            shoot(&mut app, Spell::Spark, AT - 72.0 * direction, direction);
            let stains = stains(&mut app);
            assert_eq!(stains.len(), 1);
            assert_eq!(row(&stains[0].1), SPREAD_ROW);
            assert!(spread(&stains[0].0).dot(direction) > 0.99, "{direction}");
        }
    }

    #[test]
    fn a_stain_of_an_unknown_hit_spreads_all_around() {
        let mut app = fight();
        kill(&mut app, Kind::Grunt, AT);
        assert_eq!(row(&stains(&mut app)[0].1), ROUND_ROW);
    }

    #[test]
    fn a_bomb_scorches_the_ground_and_spreads_the_killed_away_from_it() {
        let mut app = fight();
        let beside = Vec2::new(0.0, 45.0);
        enemy_at(&mut app, Kind::Grunt, AT);
        enemy_at(&mut app, Kind::Grunt, AT + beside);
        shoot(&mut app, Spell::Bomb, AT - 15.0 * Vec2::X, Vec2::X);
        let scorch = app.world().resource::<Pictures>().scorch.clone();
        let scorches = lying(&mut app)
            .iter()
            .filter(|(_, sprite)| sprite.image == scorch)
            .count();
        assert_eq!(scorches, 1);
        let stains = stains(&mut app);
        assert_eq!(stains.len(), 2);
        let thrown = stains
            .iter()
            .find(|(at, _)| at.translation.truncate() == AT + beside)
            .unwrap();
        assert_eq!(row(&thrown.1), SPREAD_ROW);
        assert!(spread(&thrown.0).y > 0.8);
    }

    #[test]
    fn remains_lie_on_the_ground_and_below_gold() {
        let mut app = fight();
        app.world_mut().resource_mut::<Laid>().0 = LAYERS - 2;
        for _ in 0..3 {
            kill(&mut app, Kind::Grunt, AT);
        }
        enemy_at(&mut app, Kind::Grunt, AT);
        shoot(&mut app, Spell::Bomb, AT, Vec2::X);
        for (at, _) in lying(&mut app) {
            assert!((GROUND_Z..GOLD_Z).contains(&at.translation.z));
        }
    }

    #[test]
    fn beyond_the_limit_the_oldest_fade_out() {
        let mut app = fight();
        let place = |index: usize| Vec2::new(index as f32, 0.0);
        for index in 0..MOST_REMAINS + 3 {
            kill(&mut app, Kind::Grunt, place(index));
        }
        run_frames(&mut app, 3);
        let alphas: Vec<f32> = lying(&mut app)
            .iter()
            .map(|(_, sprite)| sprite.color.alpha())
            .collect();
        assert!(alphas[..3].iter().all(|alpha| (0.5..1.0).contains(alpha)));
        assert!(alphas[3..].iter().all(|alpha| *alpha == 1.0));

        run_frames(&mut app, (FADE_TIME.as_secs_f32() / FRAME) as usize);
        let left = lying(&mut app);
        assert_eq!(left.len(), MOST_REMAINS);
        assert_eq!(left[0].0.translation.truncate(), place(3));
    }

    #[test]
    fn remains_stay_through_a_pause_and_until_the_fight_ends() {
        for end in [Phase::Break, Phase::Won, Phase::Lost] {
            let mut app = fight();
            kill(&mut app, Kind::Grunt, AT);
            run_frames(&mut app, 100);
            enter(&mut app, Pause::Paused);
            assert_eq!(count::<Remains>(&mut app), 1);
            enter(&mut app, end);
            assert_eq!(count::<Remains>(&mut app), 0, "{end:?}");
        }
    }
}
