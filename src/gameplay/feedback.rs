//! Makes hits visible: how a body looks when it is hit, and the damage shown beside
//! it.

use std::time::Duration;

use bevy::prelude::*;

use super::{
    Phase, Step,
    combat::{Hit, Killed, Radius},
    enemy::Enemy,
    player::Player,
};

const FLASH_TIME: Duration = Duration::from_millis(100);
const ENEMY_FLASH: Color = Color::WHITE;
const PLAYER_FLASH: Color = Color::srgb(1.0, 0.1, 0.1);

const NUMBER_TIME: Duration = Duration::from_millis(500);
const NUMBER_SPEED: f32 = 60.0;
const NUMBER_SIZE: f32 = 18.0;
const NUMBER_OFFSET: f32 = 13.0;
const ABOVE_BODIES: f32 = 2.0;

pub struct FeedbackPlugin;

impl Plugin for FeedbackPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(show_hit)
            .add_observer(leave_afterimage)
            .add_systems(
                Update,
                (fade_flashes, fade_afterimages, raise_numbers).in_set(Step::Move),
            )
            .add_systems(OnExit(Phase::Fighting), end_flashes);
    }
}

#[derive(Component)]
struct Flash {
    left: Timer,
    own_color: Color,
}

#[derive(Component)]
struct Afterimage(Timer);

#[derive(Component)]
struct DamageNumber(Timer);

fn show_hit(
    hit: On<Hit>,
    mut bodies: Query<(
        &Transform,
        &Radius,
        &mut Sprite,
        Option<&mut Flash>,
        Has<Player>,
    )>,
    mut to_the_right: Local<bool>,
    mut commands: Commands,
) {
    let Ok((transform, radius, mut sprite, flash, is_player)) = bodies.get_mut(hit.entity) else {
        return;
    };
    let color = if is_player { PLAYER_FLASH } else { ENEMY_FLASH };
    if let Some(mut flash) = flash {
        flash.left.reset();
    } else {
        commands.entity(hit.entity).try_insert(Flash {
            left: Timer::new(FLASH_TIME, TimerMode::Once),
            own_color: sprite.color,
        });
        sprite.color = color;
    }
    let side = if *to_the_right { 1.0 } else { -1.0 };
    *to_the_right = !*to_the_right;
    let beside = transform.translation.truncate() + Vec2::new(side * NUMBER_OFFSET, radius.0);
    commands.spawn(damage_number(hit.damage, color, beside));
}

fn leave_afterimage(
    killed: On<Killed>,
    enemies: Query<(&Transform, &Sprite), With<Enemy>>,
    mut commands: Commands,
) {
    if let Ok((transform, sprite)) = enemies.get(killed.entity) {
        commands.spawn((
            DespawnOnExit(Phase::Fighting),
            Afterimage(Timer::new(FLASH_TIME, TimerMode::Once)),
            Sprite {
                color: ENEMY_FLASH,
                ..sprite.clone()
            },
            *transform,
        ));
    }
}

fn damage_number(damage: f32, color: Color, position: Vec2) -> impl Bundle {
    (
        DespawnOnExit(Phase::Fighting),
        DamageNumber(Timer::new(NUMBER_TIME, TimerMode::Once)),
        Text2d::new(format!("{damage:.0}")),
        TextFont {
            font_size: FontSize::Px(NUMBER_SIZE),
            ..default()
        },
        TextColor(color),
        Transform::from_translation(position.extend(ABOVE_BODIES)),
    )
}

fn fade_flashes(
    time: Res<Time>,
    mut bodies: Query<(Entity, &mut Sprite, &mut Flash)>,
    mut commands: Commands,
) {
    for (entity, mut sprite, mut flash) in &mut bodies {
        if flash.left.tick(time.delta()).is_finished() {
            sprite.color = flash.own_color;
            commands.entity(entity).try_remove::<Flash>();
        }
    }
}

fn fade_afterimages(
    time: Res<Time>,
    mut afterimages: Query<(Entity, &mut Afterimage)>,
    mut commands: Commands,
) {
    for (entity, mut afterimage) in &mut afterimages {
        if afterimage.0.tick(time.delta()).is_finished() {
            commands.entity(entity).despawn();
        }
    }
}

fn end_flashes(mut bodies: Query<(Entity, &mut Sprite, &Flash)>, mut commands: Commands) {
    for (entity, mut sprite, flash) in &mut bodies {
        sprite.color = flash.own_color;
        commands.entity(entity).try_remove::<Flash>();
    }
}

fn raise_numbers(
    time: Res<Time>,
    mut numbers: Query<(Entity, &mut Transform, &mut DamageNumber)>,
    mut commands: Commands,
) {
    for (entity, mut transform, mut number) in &mut numbers {
        transform.translation.y += NUMBER_SPEED * time.delta_secs();
        if number.0.tick(time.delta()).is_finished() {
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::time::TimeUpdateStrategy;

    use super::*;
    use crate::gameplay::{
        Pause,
        combat::CombatPlugin,
        enemy::{EnemyPlugin, enemy},
        player::PlayerPlugin,
        projectile::{ProjectilePlugin, release},
        spell::{Spell, next_cast},
        testing::{count, playing, run_frames},
    };

    const AT: Vec2 = Vec2::new(300.0, 100.0);
    const FRAMES_PER_FLASH: usize = 4;
    const FRAMES_PER_NUMBER: usize = 20;

    fn fight() -> App {
        let mut app = playing((
            CombatPlugin,
            PlayerPlugin,
            EnemyPlugin,
            ProjectilePlugin,
            FeedbackPlugin,
        ));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(
            FLASH_TIME / FRAMES_PER_FLASH as u32,
        ));
        app
    }

    fn enemy_at(app: &mut App, position: Vec2) -> Entity {
        let still = Enemy {
            speed: 0.0,
            damage: 7.0,
        };
        app.world_mut().spawn(enemy(still, 100.0, position)).id()
    }

    fn player(app: &mut App) -> Entity {
        app.world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap()
    }

    fn hit(app: &mut App, entity: Entity, damage: f32) {
        app.world_mut().trigger(Hit { entity, damage });
        app.world_mut().flush();
    }

    fn color(app: &App, entity: Entity) -> Color {
        app.world().get::<Sprite>(entity).unwrap().color
    }

    fn numbers(app: &mut App) -> Vec<(String, Vec2)> {
        app.world_mut()
            .query_filtered::<(&Text2d, &Transform), With<DamageNumber>>()
            .iter(app.world())
            .map(|(text, transform)| (text.0.clone(), transform.translation.truncate()))
            .collect()
    }

    fn set_pause(app: &mut App, pause: Pause) {
        app.world_mut()
            .resource_mut::<NextState<Pause>>()
            .set(pause);
    }

    #[test]
    fn a_spark_makes_the_enemy_it_hits_flash_white_and_shows_a_10_there() {
        let mut app = fight();
        let target = enemy_at(&mut app, AT);
        let cast = next_cast(&[Some(Spell::Spark)], 0).unwrap();
        release(cast.shots, AT, Vec2::X, &mut app.world_mut().commands());
        run_frames(&mut app, 1);
        assert_eq!(color(&app, target), ENEMY_FLASH);
        let shown = numbers(&mut app);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].0, "10");
        assert!(shown[0].1.distance(AT) < 20.0);
    }

    #[test]
    fn a_bite_makes_the_player_flash_red() {
        let mut app = fight();
        let player = player(&mut app);
        let own = color(&app, player);
        enemy_at(&mut app, Vec2::ZERO);
        run_frames(&mut app, 1);
        assert_eq!(color(&app, player), PLAYER_FLASH);
        assert_eq!(numbers(&mut app)[0].0, "7");
        run_frames(&mut app, FRAMES_PER_FLASH);
        assert_eq!(color(&app, player), own);
    }

    #[test]
    fn a_second_hit_restarts_the_flash_and_the_own_colour_still_returns() {
        let mut app = fight();
        let target = enemy_at(&mut app, AT);
        let own = color(&app, target);
        hit(&mut app, target, 1.0);
        run_frames(&mut app, FRAMES_PER_FLASH - 1);
        hit(&mut app, target, 1.0);
        run_frames(&mut app, FRAMES_PER_FLASH - 1);
        assert_eq!(color(&app, target), ENEMY_FLASH);
        run_frames(&mut app, 1);
        assert_eq!(color(&app, target), own);
    }

    #[test]
    fn two_hits_in_one_frame_show_their_numbers_side_by_side_and_the_own_colour_returns() {
        let mut app = fight();
        let target = enemy_at(&mut app, AT);
        let own = color(&app, target);
        let mut commands = app.world_mut().commands();
        for damage in [10.0, 25.0] {
            commands.trigger(Hit {
                entity: target,
                damage,
            });
        }
        app.world_mut().flush();
        let mut shown: Vec<_> = numbers(&mut app)
            .into_iter()
            .map(|(text, _)| text)
            .collect();
        shown.sort();
        assert_eq!(shown, ["10", "25"]);
        run_frames(&mut app, FRAMES_PER_FLASH);
        assert_eq!(color(&app, target), own);
    }

    #[test]
    fn a_number_rises_and_is_gone_after_half_a_second() {
        let mut app = fight();
        let target = enemy_at(&mut app, AT);
        hit(&mut app, target, 1.0);
        let start = numbers(&mut app)[0].1;
        run_frames(&mut app, FRAMES_PER_NUMBER - 1);
        let end = numbers(&mut app)[0].1;
        assert_eq!(end.x, start.x);
        assert!(end.y > start.y + 20.0);
        run_frames(&mut app, 1);
        assert!(numbers(&mut app).is_empty());
    }

    #[test]
    fn a_hit_that_kills_still_shows_its_number() {
        let mut app = fight();
        let target = enemy_at(&mut app, AT);
        hit(&mut app, target, 100.0);
        run_frames(&mut app, 1);
        assert_eq!(count::<Enemy>(&mut app), 0);
        assert_eq!(numbers(&mut app)[0].0, "100");
    }

    fn kill_enemy(app: &mut App) -> Sprite {
        let target = enemy_at(app, AT);
        let sprite = app.world().get::<Sprite>(target).unwrap().clone();
        hit(app, target, 100.0);
        sprite
    }

    #[test]
    fn a_killed_enemy_leaves_its_shape_in_white_for_the_length_of_a_flash() {
        let mut app = fight();
        let body = kill_enemy(&mut app);
        run_frames(&mut app, FRAMES_PER_FLASH - 1);
        assert_eq!(count::<Enemy>(&mut app), 0);
        let (sprite, transform) = app
            .world_mut()
            .query_filtered::<(&Sprite, &Transform), With<Afterimage>>()
            .single(app.world())
            .unwrap();
        assert_eq!(sprite.color, ENEMY_FLASH);
        assert_eq!(sprite.custom_size, body.custom_size);
        assert_eq!(transform.translation.truncate(), AT);
        run_frames(&mut app, 1);
        assert_eq!(count::<Afterimage>(&mut app), 0);
    }

    #[test]
    fn the_shape_of_a_killed_enemy_stays_while_paused_and_goes_with_the_fight() {
        let mut app = fight();
        kill_enemy(&mut app);
        set_pause(&mut app, Pause::Paused);
        run_frames(&mut app, 2 * FRAMES_PER_FLASH);
        assert_eq!(count::<Afterimage>(&mut app), 1);
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(Phase::Break);
        run_frames(&mut app, 1);
        assert_eq!(count::<Afterimage>(&mut app), 0);
    }

    #[test]
    fn flashes_and_numbers_stand_still_while_paused() {
        let mut app = fight();
        let target = enemy_at(&mut app, AT);
        let own = color(&app, target);
        hit(&mut app, target, 1.0);
        let before = numbers(&mut app);
        set_pause(&mut app, Pause::Paused);
        run_frames(&mut app, 2 * FRAMES_PER_NUMBER);
        assert_eq!(color(&app, target), ENEMY_FLASH);
        assert_eq!(numbers(&mut app), before);
        set_pause(&mut app, Pause::Running);
        run_frames(&mut app, FRAMES_PER_NUMBER);
        assert_eq!(color(&app, target), own);
        assert!(numbers(&mut app).is_empty());
    }

    #[test]
    fn the_end_of_the_fight_clears_numbers_and_gives_the_player_its_colour_back() {
        for end in [Phase::Break, Phase::Won, Phase::Lost] {
            let mut app = fight();
            let player = player(&mut app);
            let own = color(&app, player);
            hit(&mut app, player, 1.0);
            app.world_mut().resource_mut::<NextState<Phase>>().set(end);
            run_frames(&mut app, 1);
            assert_eq!(color(&app, player), own);
            assert!(numbers(&mut app).is_empty());
        }
    }
}
