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
const OFFSET_PER_SIZE: f32 = 0.75;
const ONE_NUMBER_WITHIN: Duration = Duration::from_millis(200);
const OUTLINE_WIDTH: f32 = 1.5;
const BENEATH_NUMBER: f32 = -0.05;

struct NumberStyle {
    color: Color,
    size: f32,
    z: f32,
}

const ENEMY_NUMBER: NumberStyle = NumberStyle {
    color: Color::WHITE,
    size: 18.0,
    z: 3.0,
};
const PLAYER_NUMBER: NumberStyle = NumberStyle {
    color: Color::srgb(1.0, 0.32, 0.26),
    size: 22.0,
    z: 3.1,
};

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
struct DamageNumber {
    left: Timer,
    body: Entity,
    damage: f32,
    side: f32,
}

fn show_hit(
    hit: On<Hit>,
    mut bodies: Query<(
        &Transform,
        &Radius,
        &mut Sprite,
        Option<&mut Flash>,
        Has<Player>,
    )>,
    mut numbers: Query<(Entity, &mut DamageNumber, &Children)>,
    mut texts: Query<&mut Text2d>,
    mut commands: Commands,
) {
    let Ok((transform, radius, mut sprite, flash, is_player)) = bodies.get_mut(hit.entity) else {
        return;
    };
    let (color, style) = if is_player {
        (PLAYER_FLASH, PLAYER_NUMBER)
    } else {
        (ENEMY_FLASH, ENEMY_NUMBER)
    };
    if let Some(mut flash) = flash {
        flash.left.reset();
    } else {
        commands.entity(hit.entity).try_insert(Flash {
            left: Timer::new(FLASH_TIME, TimerMode::Once),
            own_color: sprite.color,
        });
        sprite.color = color;
    }
    let latest = numbers
        .iter_mut()
        .filter(|(_, number, _)| number.body == hit.entity)
        .min_by_key(|(_, number, _)| number.left.elapsed());
    let side = match latest {
        Some((entity, mut number, outline)) if number.left.elapsed() < ONE_NUMBER_WITHIN => {
            number.damage += hit.damage;
            for part in outline.iter().chain([entity]) {
                if let Ok(mut text) = texts.get_mut(part) {
                    text.0 = written(number.damage);
                }
            }
            return;
        }
        Some((_, number, _)) => -number.side,
        None => -1.0,
    };
    let number = DamageNumber {
        left: Timer::new(NUMBER_TIME, TimerMode::Once),
        body: hit.entity,
        damage: hit.damage,
        side,
    };
    let beside =
        transform.translation.truncate() + Vec2::new(side * OFFSET_PER_SIZE * style.size, radius.0);
    commands.spawn(damage_number(number, style, beside));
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

fn written(damage: f32) -> String {
    format!("{damage:.0}")
}

fn damage_number(number: DamageNumber, style: NumberStyle, position: Vec2) -> impl Bundle {
    let text = |color: Color| {
        (
            Text2d::new(written(number.damage)),
            TextFont {
                font_size: FontSize::Px(style.size),
                ..default()
            },
            TextColor(color),
        )
    };
    let outline = |x: f32, y: f32| {
        (
            text(Color::BLACK),
            Transform::from_xyz(x * OUTLINE_WIDTH, y * OUTLINE_WIDTH, BENEATH_NUMBER),
        )
    };
    (
        DespawnOnExit(Phase::Fighting),
        text(style.color),
        Transform::from_translation(position.extend(style.z)),
        children![
            outline(-1.0, -1.0),
            outline(-1.0, 1.0),
            outline(1.0, -1.0),
            outline(1.0, 1.0),
        ],
        number,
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
        if number.left.tick(time.delta()).is_finished() {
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
        arena::Level,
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

    fn texts(app: &mut App) -> Vec<String> {
        numbers(app).into_iter().map(|(text, _)| text).collect()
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
        release(
            cast.shots,
            AT,
            Vec2::X,
            &Level::default(),
            &mut app.world_mut().commands(),
        );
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
    fn two_hits_in_one_frame_show_one_number_for_both_and_the_own_colour_returns() {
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
        assert_eq!(texts(&mut app), ["35"]);
        let mut parts = app.world_mut().query::<&Text2d>();
        assert!(parts.iter(app.world()).all(|text| text.0 == "35"));
        run_frames(&mut app, FRAMES_PER_FLASH);
        assert_eq!(color(&app, target), own);
    }

    #[test]
    fn the_numbers_of_a_body_bitten_every_frame_do_not_cover_each_other() {
        let mut app = fight();
        let player = player(&mut app);
        let mut most = 0;
        for _ in 0..4 * FRAMES_PER_NUMBER {
            hit(&mut app, player, 7.0);
            run_frames(&mut app, 1);
            let shown = numbers(&mut app);
            most = most.max(shown.len());
            for (index, (_, a)) in shown.iter().enumerate() {
                for (_, b) in &shown[..index] {
                    let apart = (*a - *b).abs();
                    let beside = apart.x >= 2.0 * OFFSET_PER_SIZE * PLAYER_NUMBER.size - 0.01;
                    assert!(beside || apart.y >= PLAYER_NUMBER.size, "{a} {b}");
                }
            }
        }
        assert!((2..=3).contains(&most), "{most}");
    }

    #[test]
    fn bodies_hit_at_once_each_show_their_own_number() {
        let mut app = fight();
        for (damage, position) in [(3.0, AT), (4.0, -AT)] {
            let target = enemy_at(&mut app, position);
            hit(&mut app, target, damage);
        }
        assert_eq!(texts(&mut app), ["3", "4"]);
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
