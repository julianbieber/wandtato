//! What tells the player about the boss: how much health he has left, and where he is about
//! to charge.

use bevy::prelude::*;

use super::{
    Phase, Step,
    arena::Level,
    boss::Boss,
    combat::{Health, Radius},
    light::Light,
};
use crate::theme::{DRIED_BLOOD, HOLLOW};

const BELOW_THE_HUD: f32 = 46.0;
const BAR_WIDTH: f32 = 50.0;
const BAR_HEIGHT: f32 = 14.0;
const BAR: Color = Color::srgb(0.72, 0.1, 0.07);

const ABOVE_DARKNESS: f32 = 2.05;
const WHOLE_LANE: Color = Color::srgba(1.0, 0.12, 0.06, 0.07);
const FILLED_LANE: Color = Color::srgba(1.0, 0.12, 0.06, 0.13);
const GLARE: LinearRgba = LinearRgba::rgb(2.4, 0.16, 0.08);
const GLARE_RADIUS: f32 = 300.0;

/// Shows a bar for every boss across the top of the arena, and a lane on the ground that
/// fills up while he warns. Needs a renderer.
pub struct BossReadoutPlugin;

impl Plugin for BossReadoutPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(show_bar)
            .add_observer(draw_lane)
            .add_systems(Update, (empty_bar, fill_lane, glare).after(Step::Collide));
    }
}

#[derive(Component)]
struct Bar {
    boss: Entity,
}

#[derive(Component)]
struct Lane {
    boss: Entity,
    fills_up: bool,
}

fn show_bar(added: On<Add<Boss>>, mut commands: Commands) {
    commands.spawn((
        DespawnOnExit(Phase::Fighting),
        Node {
            position_type: PositionType::Absolute,
            top: px(BELOW_THE_HUD),
            width: percent(100),
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![(
            Node {
                width: percent(BAR_WIDTH),
                height: px(BAR_HEIGHT),
                border: px(2).all(),
                ..default()
            },
            BackgroundColor(HOLLOW),
            BorderColor::all(DRIED_BLOOD),
            children![(
                Bar { boss: added.entity },
                Node {
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                BackgroundColor(BAR),
            )],
        )],
    ));
}

fn empty_bar(healths: Query<&Health>, mut bars: Query<(&Bar, &mut Node)>) {
    for (bar, mut node) in &mut bars {
        let left = healths
            .get(bar.boss)
            .map_or(0.0, |health| health.current / health.max);
        let width = percent(100.0 * left);
        if node.width != width {
            node.width = width;
        }
    }
}

fn draw_lane(added: On<Add<Boss>>, mut commands: Commands) {
    for (color, fills_up) in [(WHOLE_LANE, false), (FILLED_LANE, true)] {
        commands.spawn((
            DespawnOnExit(Phase::Fighting),
            Lane {
                boss: added.entity,
                fills_up,
            },
            Sprite::from_color(color, Vec2::ZERO),
            Visibility::Hidden,
        ));
    }
}

fn fill_lane(
    level: Res<Level>,
    bosses: Query<(&Boss, &Transform, &Radius), Without<Lane>>,
    mut lanes: Query<(&Lane, &mut Transform, &mut Sprite, &mut Visibility)>,
) {
    for (lane, mut transform, mut sprite, mut visibility) in &mut lanes {
        let warned = bosses
            .get(lane.boss)
            .ok()
            .and_then(|(boss, at, radius)| Some((boss.charge()?, boss.warning()?, at, radius.0)));
        let Some((charge, warning, at, radius)) = warned else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let from = at.translation.truncate();
        let end = from + charge + charge.normalize_or_zero() * radius;
        let end = level.wall_between(from, end).unwrap_or(end);
        let share = if lane.fills_up { warning } else { 1.0 };
        let length = from.distance(end) * share;
        *transform = Transform {
            translation: from.lerp(end, share / 2.0).extend(ABOVE_DARKNESS),
            rotation: Quat::from_rotation_z(charge.to_angle()),
            ..default()
        };
        sprite.custom_size = Some(Vec2::new(length, 2.0 * radius));
        visibility.set_if_neq(Visibility::Inherited);
    }
}

fn glare(bosses: Query<(Entity, &Boss, Has<Light>)>, mut commands: Commands) {
    for (entity, boss, is_lit) in &bosses {
        match boss.warning() {
            Some(warning) => {
                let light = Light::steady(GLARE * warning, GLARE_RADIUS);
                commands.entity(entity).try_insert(light);
            }
            None if is_lit => {
                commands.entity(entity).try_remove::<Light>();
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        boss::{BossPlugin, boss},
        combat::{CombatPlugin, Hit},
        enemy::{Enemy, EnemyPlugin},
        player::PlayerPlugin,
        testing::{count, playing, run_frames},
    };

    fn fight() -> (App, Entity) {
        let mut app = playing((
            CombatPlugin,
            PlayerPlugin,
            EnemyPlugin,
            BossPlugin,
            BossReadoutPlugin,
        ));
        let grunt = Enemy {
            speed: 100.0,
            damage: 1.0,
        };
        let boss = boss(grunt, 10.0, Vec2::new(480.0, 0.0));
        let boss = app.world_mut().spawn(boss).id();
        run_frames(&mut app, 1);
        (app, boss)
    }

    fn bar(app: &mut App) -> Val {
        let mut bars = app.world_mut().query_filtered::<&Node, With<Bar>>();
        bars.single(app.world()).unwrap().width
    }

    fn lanes(app: &mut App) -> Vec<Vec2> {
        app.world_mut()
            .query_filtered::<(&Sprite, &Visibility), With<Lane>>()
            .iter(app.world())
            .filter(|(_, visibility)| **visibility != Visibility::Hidden)
            .map(|(sprite, _)| sprite.custom_size.unwrap())
            .collect()
    }

    #[test]
    fn the_bar_falls_by_as_much_as_he_is_hurt_and_is_gone_with_the_fight() {
        let (mut app, entity) = fight();
        assert_eq!(bar(&mut app), percent(100));
        let damage = app.world().get::<Health>(entity).unwrap().max / 4.0;
        for left in [75, 50, 25] {
            app.world_mut().trigger(Hit { entity, damage });
            run_frames(&mut app, 1);
            assert_eq!(bar(&mut app), percent(left));
        }
        app.world_mut().trigger(Hit { entity, damage });
        run_frames(&mut app, 1);
        assert_eq!(count::<Bar>(&mut app), 0);
    }

    #[test]
    fn a_lane_as_wide_as_he_is_shows_and_fills_up_only_while_he_warns() {
        let (mut app, entity) = fight();
        let mut filled = Vec::new();
        for _ in 0..60 {
            run_frames(&mut app, 1);
            let is_warning = app.world().get::<Boss>(entity).unwrap().warning().is_some();
            let is_lit = app.world().get::<Light>(entity).is_some();
            let lanes = lanes(&mut app);
            assert_eq!(lanes.len(), if is_warning { 2 } else { 0 });
            assert_eq!(is_lit, is_warning);
            if let [whole, part] = lanes[..] {
                assert_eq!((whole.y, part.y), (96.0, 96.0));
                filled.push(part.x / whole.x);
            }
        }
        assert!(filled.len() >= 9);
        assert!(filled[..9].is_sorted() && filled[8] > filled[0] + 0.7);
    }
}
