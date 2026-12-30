//! Wands: they aim at the enemy nearest to the player and fire on their own.

use std::time::Duration;

use bevy::prelude::*;

use super::{
    Step,
    enemy::Enemy,
    player::Player,
    projectile::{Projectile, projectile},
};

const PROJECTILE_SPEED: f32 = 600.0;
const PROJECTILE_RADIUS: f32 = 4.0;
const DAMAGE: f32 = 10.0;
const CAST_DELAY: Duration = Duration::from_millis(400);

pub struct WandPlugin;

impl Plugin for WandPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(equip_player)
            .add_systems(Update, fire.in_set(Step::Fire));
    }
}

/// A wand, held by being a child of the player.
#[derive(Component)]
pub struct Wand {
    cast_delay: Timer,
}

fn equip_player(player: On<Add<Player>>, mut commands: Commands) {
    let mut cast_delay = Timer::new(CAST_DELAY, TimerMode::Once);
    cast_delay.finish();
    commands.spawn((Wand { cast_delay }, ChildOf(player.entity)));
}

fn fire(
    time: Res<Time>,
    player: Single<&Transform, With<Player>>,
    enemies: Query<&Transform, With<Enemy>>,
    mut wands: Query<&mut Wand>,
    mut commands: Commands,
) {
    let from = player.translation.truncate();
    let target = nearest(from, enemies.iter().map(|at| at.translation.truncate()));
    for mut wand in &mut wands {
        wand.cast_delay.tick(time.delta());
        let Some(target) = target.filter(|_| wand.cast_delay.is_finished()) else {
            continue;
        };
        wand.cast_delay.reset();
        commands.spawn(projectile(
            Projectile {
                velocity: (target - from).normalize_or(Vec2::X) * PROJECTILE_SPEED,
                damage: DAMAGE,
            },
            PROJECTILE_RADIUS,
            from,
        ));
    }
}

fn nearest(from: Vec2, targets: impl Iterator<Item = Vec2>) -> Option<Vec2> {
    targets.min_by(|a, b| {
        from.distance_squared(*a)
            .total_cmp(&from.distance_squared(*b))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        enemy::enemy,
        player::PlayerPlugin,
        testing::{count, playing, run_frames},
    };

    const STILL: Enemy = Enemy {
        speed: 0.0,
        damage: 0.0,
    };

    #[test]
    fn the_nearest_target_is_picked() {
        let targets = [Vec2::new(9.0, 0.0), Vec2::new(0.0, -3.0), Vec2::splat(5.0)];
        assert_eq!(nearest(Vec2::ZERO, targets.into_iter()), Some(targets[1]));
        assert_eq!(nearest(Vec2::ZERO, std::iter::empty()), None);
    }

    #[test]
    fn a_wand_waits_for_an_enemy_and_then_out_its_cast_delay() {
        let mut app = playing((PlayerPlugin, WandPlugin));
        run_frames(&mut app, 5);
        assert_eq!(count::<Projectile>(&mut app), 0);
        app.world_mut()
            .spawn(enemy(STILL, 10.0, Vec2::new(0.0, 200.0)));
        run_frames(&mut app, 1);
        assert_eq!(count::<Projectile>(&mut app), 1);
        run_frames(&mut app, 3);
        assert_eq!(count::<Projectile>(&mut app), 1);
        run_frames(&mut app, 2);
        assert_eq!(count::<Projectile>(&mut app), 2);
    }

    #[test]
    fn a_shot_flies_at_the_enemy() {
        let mut app = playing((PlayerPlugin, WandPlugin));
        app.world_mut()
            .spawn(enemy(STILL, 10.0, Vec2::new(0.0, -200.0)));
        run_frames(&mut app, 1);
        let shot = app
            .world_mut()
            .query::<&Projectile>()
            .single(app.world())
            .unwrap();
        assert_eq!(shot.velocity, Vec2::new(0.0, -PROJECTILE_SPEED));
    }
}
