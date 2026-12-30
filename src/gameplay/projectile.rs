//! Projectiles in flight: they travel straight and hurt the first enemy they touch.

use bevy::prelude::*;

use super::{
    Step,
    arena::ARENA_SIZE,
    combat::{Hit, Radius, touching},
    enemy::Enemy,
};
use crate::screens::Screen;

pub struct ProjectilePlugin;

impl Plugin for ProjectilePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                fly.in_set(Step::Move),
                (strike, drop_strays).chain().in_set(Step::Collide),
            ),
        );
    }
}

#[derive(Component, Clone, Copy)]
pub struct Projectile {
    pub velocity: Vec2,
    pub damage: f32,
}

/// A complete projectile to spawn at `position`, lasting until it hits an enemy,
/// leaves the arena or the run is left.
pub fn projectile(projectile: Projectile, radius: f32, position: Vec2) -> impl Bundle {
    (
        DespawnOnExit(Screen::Gameplay),
        projectile,
        Radius(radius),
        Sprite::from_color(Color::srgb(1.0, 0.9, 0.4), Vec2::splat(2.0 * radius)),
        Transform::from_translation(position.extend(1.0)),
    )
}

fn fly(time: Res<Time>, mut projectiles: Query<(&mut Transform, &Projectile)>) {
    for (mut transform, projectile) in &mut projectiles {
        transform.translation += (projectile.velocity * time.delta_secs()).extend(0.0);
    }
}

fn strike(
    projectiles: Query<(Entity, &Transform, &Radius, &Projectile)>,
    enemies: Query<(Entity, &Transform, &Radius), With<Enemy>>,
    mut commands: Commands,
) {
    for (entity, transform, radius, projectile) in &projectiles {
        let struck = enemies
            .iter()
            .find(|(_, enemy_at, enemy_radius)| {
                touching(transform, *radius, enemy_at, **enemy_radius)
            })
            .map(|(enemy, ..)| enemy);
        if let Some(enemy) = struck {
            commands.trigger(Hit {
                entity: enemy,
                damage: projectile.damage,
            });
            commands.entity(entity).despawn();
        }
    }
}

fn drop_strays(projectiles: Query<(Entity, &Transform), With<Projectile>>, mut commands: Commands) {
    let limit = ARENA_SIZE / 2.0;
    for (entity, transform) in &projectiles {
        if transform.translation.truncate().abs().cmpgt(limit).any() {
            commands.entity(entity).try_despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        combat::{CombatPlugin, Health},
        enemy::enemy,
        testing::{count, playing, run_frames},
    };

    const STILL: Enemy = Enemy {
        speed: 0.0,
        damage: 0.0,
    };

    fn shot(velocity: Vec2) -> impl Bundle {
        projectile(
            Projectile {
                velocity,
                damage: 4.0,
            },
            4.0,
            Vec2::ZERO,
        )
    }

    #[test]
    fn a_projectile_hurts_one_enemy_and_is_spent() {
        let mut app = playing((CombatPlugin, ProjectilePlugin));
        for _ in 0..2 {
            app.world_mut()
                .spawn(enemy(STILL, 10.0, Vec2::new(50.0, 0.0)));
        }
        app.world_mut().spawn(shot(Vec2::new(500.0, 0.0)));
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
    fn a_projectile_that_misses_is_gone_past_the_edge() {
        let mut app = playing(ProjectilePlugin);
        app.world_mut().spawn(shot(Vec2::new(0.0, 1000.0)));
        run_frames(&mut app, 3);
        assert_eq!(count::<Projectile>(&mut app), 1);
        run_frames(&mut app, 1);
        assert_eq!(count::<Projectile>(&mut app), 0);
    }
}
