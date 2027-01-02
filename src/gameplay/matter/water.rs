//! What water on the ground does to those who stand in it.

use std::f32::consts::TAU;

use bevy::prelude::*;

use super::{Grains, lying::cell_at};
use crate::gameplay::{Step, combat::Radius, enemy::Enemy};

const SPEED_KEPT: f32 = 0.5;
const PLACES_UNDER_A_BODY: usize = 24;
const LEAST_WET_PLACES: usize = 6;
const FOOT: f32 = 0.8;
const GOLDEN_TURN: f32 = 0.381_966;

pub fn wade(app: &mut App) {
    app.add_systems(Update, slow_in_water.in_set(Step::Collide));
}

#[derive(Component)]
struct Wading {
    dry_speed: f32,
}

fn slow_in_water(
    grains: Res<Grains>,
    mut enemies: Query<(Entity, &Transform, &Radius, &mut Enemy, Option<&Wading>)>,
    mut commands: Commands,
) {
    for (entity, at, radius, mut enemy, wading) in &mut enemies {
        let is_wet = grains.is_wet_under(at.translation.truncate(), radius.0);
        match wading {
            None if is_wet => {
                let dry_speed = enemy.speed;
                enemy.speed *= SPEED_KEPT;
                commands.entity(entity).try_insert(Wading { dry_speed });
            }
            Some(wading) if !is_wet => {
                enemy.speed = wading.dry_speed;
                commands.entity(entity).try_remove::<Wading>();
            }
            _ => {}
        }
    }
}

impl Grains {
    fn is_wet_under(&self, at: Vec2, radius: f32) -> bool {
        let wet = (0..PLACES_UNDER_A_BODY)
            .map(|place| {
                let out = ((place as f32 + 0.5) / PLACES_UNDER_A_BODY as f32).sqrt();
                let turn = place as f32 * GOLDEN_TURN * TAU;
                at + Vec2::from_angle(turn) * out * radius * FOOT
            })
            .filter(|place| self.lying.column(cell_at(*place)).is_wet());
        wet.take(LEAST_WET_PLACES).count() == LEAST_WET_PLACES
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        arena::Level,
        boss::{BossPlugin, boss},
        combat::CombatPlugin,
        enemy::{EnemyPlugin, Kind, enemy_of_kind},
        matter::{
            Glowing, Grain, Matter, MatterPlugin,
            lying::{cells_within, centre_of},
        },
        player::{Player, PlayerPlugin},
        projectile::{ProjectilePlugin, release},
        spell::{Spell, next_cast},
        testing::{FRAME, playing, run_frames},
    };

    const WALKER: Enemy = Enemy {
        speed: 60.0,
        damage: 0.0,
    };

    fn fight() -> App {
        playing((
            CombatPlugin,
            PlayerPlugin,
            EnemyPlugin,
            BossPlugin,
            ProjectilePlugin,
            MatterPlugin,
        ))
    }

    fn cast(app: &mut App, spells: &[Spell], from: Vec2, direction: Vec2) {
        let slots: Vec<_> = spells.iter().copied().map(Some).collect();
        let shots = next_cast(&slots, 0).unwrap().shots;
        let level = Level::default();
        release(
            shots,
            from,
            direction,
            &level,
            &mut app.world_mut().commands(),
        );
    }

    fn grains(app: &App) -> &Grains {
        app.world().resource::<Grains>()
    }

    fn lay(app: &mut App, matter: Matter, at: Vec2, half: Vec2) {
        let mut grains = app.world_mut().resource_mut::<Grains>();
        let cells = cells_within(at, half.length());
        for (cell, _) in cells.filter(|(_, off)| off.abs().cmplt(half).all()) {
            grains.lying.grow(Grain { matter, shade: 0 }, cell);
            if matter.glows_for().is_some() {
                let heat = 1.0;
                grains.glowing.push(Glowing { cell, matter, heat });
            }
        }
    }

    fn wet_within(app: &App, at: Vec2, reach: f32) -> f32 {
        let cells: Vec<_> = cells_within(at, reach).collect();
        let wet = cells
            .iter()
            .filter(|(cell, _)| grains(app).lying.column(*cell).is_wet());
        wet.count() as f32 / cells.len() as f32
    }

    fn place(app: &App, entity: Entity) -> Vec2 {
        let at = app.world().get::<Transform>(entity).unwrap();
        at.translation.truncate()
    }

    fn player(app: &mut App) -> Entity {
        app.world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap()
    }

    #[test]
    fn of_two_equal_crowds_the_one_that_crosses_a_puddle_falls_behind() {
        let mut app = fight();
        let crowd = |app: &mut App, side: f32| {
            [-26.0, 0.0, 26.0].map(|y| {
                let at = Vec2::new(300.0 * side, y);
                let grunt = enemy_of_kind(Kind::Grunt, WALKER, 100.0, at);
                app.world_mut().spawn(grunt).id()
            })
        };
        let [through_water, over_ground] = [1.0, -1.0].map(|side| crowd(&mut app, side));
        cast(
            &mut app,
            &[Spell::WaterFlask],
            Vec2::new(150.0, 0.0),
            Vec2::X,
        );
        run_frames(&mut app, 30);
        let way_left = |crowd: [Entity; 3]| {
            let left = crowd.map(|it| place(&app, it).length());
            left.iter().sum::<f32>() / 3.0
        };
        let behind = way_left(through_water) - way_left(over_ground);
        assert!(behind > 25.0, "{behind}");
    }

    #[test]
    fn every_kind_walks_at_half_its_speed_in_water_and_at_its_own_again_beyond() {
        for kind in [Kind::Grunt, Kind::Runner, Kind::Brute, Kind::Spitter] {
            let mut app = fight();
            let start = Vec2::new(500.0, 0.0);
            let enemy = enemy_of_kind(kind, WALKER, 100.0, start);
            let enemy = app.world_mut().spawn(enemy).id();
            lay(&mut app, Matter::Water, start, Vec2::splat(30.0));
            let step = |app: &mut App| {
                let from = place(app, enemy);
                run_frames(app, 1);
                from.distance(place(app, enemy)) / FRAME
            };
            let dry = WALKER.speed * kind.traits().speed;
            step(&mut app);
            assert!((step(&mut app) - dry * SPEED_KEPT).abs() < 0.1, "{kind:?}");
            for _ in 0..35 {
                step(&mut app);
            }
            assert!((step(&mut app) - dry).abs() < 0.1, "{kind:?}");
        }
    }

    #[test]
    fn the_boss_wades_but_charges_through_water_as_over_ground() {
        let way = |is_wet: bool, seconds: f32| {
            let mut app = fight();
            app.insert_resource(Level::for_boss(1));
            let start = Vec2::new(480.0, 0.0);
            let boss = app.world_mut().spawn(boss(WALKER, 1000.0, start)).id();
            if is_wet {
                lay(&mut app, Matter::Water, start, Vec2::new(900.0, 60.0));
            }
            let from = place(&app, boss);
            run_frames(&mut app, (seconds / FRAME) as usize);
            from.distance(place(&app, boss))
        };
        let (wet, dry) = (way(true, 2.0), way(false, 2.0));
        assert!(wet < 0.6 * dry, "{wet} {dry}");
        let (wet, dry) = (way(true, 4.0) - wet, way(false, 4.0) - dry);
        assert!(wet > 0.9 * dry, "{wet} {dry}");
    }

    #[test]
    fn the_player_walks_through_water_as_over_ground() {
        let way = |is_wet: bool| {
            let mut app = fight();
            if is_wet {
                lay(&mut app, Matter::Water, Vec2::ZERO, Vec2::splat(200.0));
            }
            let player = player(&mut app);
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.press(KeyCode::KeyD);
            run_frames(&mut app, 5);
            place(&app, player).x
        };
        assert!(way(true) > 50.0);
        assert_eq!(way(true), way(false));
    }

    #[test]
    fn a_water_flask_bursts_into_a_puddle_also_beside_the_player_and_it_stays() {
        for x in [60.0, 280.0] {
            let mut app = fight();
            let still = Enemy {
                speed: 0.0,
                damage: 0.0,
            };
            let target = enemy_of_kind(Kind::Grunt, still, 100.0, Vec2::new(x, 0.0));
            app.world_mut().spawn(target);
            cast(&mut app, &[Spell::WaterFlask], Vec2::ZERO, Vec2::X);
            run_frames(&mut app, 20);
            let wet = wet_within(&app, Vec2::new(x - 10.0, 0.0), 30.0);
            assert!(wet > 0.8, "{wet}");
            run_frames(&mut app, 300);
            assert_eq!(wet_within(&app, Vec2::new(x - 10.0, 0.0), 30.0), wet);
        }
    }

    fn burning_near(app: &App, x: f32, reach: f32) -> usize {
        let burning = grains(app).burning();
        burning.filter(|(at, _)| (at.x - x).abs() < reach).count()
    }

    #[test]
    fn a_water_flask_thrown_into_burning_oil_leaves_a_gap_in_the_fire() {
        let burnt = |spells: &[Spell]| {
            let mut app = fight();
            let middle = Vec2::new(350.0, 0.0);
            lay(&mut app, Matter::Oil, middle, Vec2::new(150.0, 22.0));
            lay(&mut app, Matter::Ember, middle, Vec2::new(150.0, 4.0));
            let still = Enemy {
                speed: 0.0,
                damage: 0.0,
            };
            let target = enemy_of_kind(Kind::Grunt, still, 1000.0, middle);
            app.world_mut().spawn(target);
            run_frames(&mut app, 8);
            assert!(burning_near(&app, 350.0, 20.0) > 200);
            cast(&mut app, spells, Vec2::new(200.0, 0.0), Vec2::X);
            run_frames(&mut app, 16);
            [230.0, 335.0, 470.0].map(|x| burning_near(&app, x, 20.0))
        };
        let [before, gap, behind] = burnt(&[Spell::WaterFlask]);
        assert!(before > 200 && behind > 200, "{before} {behind}");
        assert!(gap * 20 < before, "{gap} of {before}");
        assert!(burnt(&[Spell::Spark])[1] > 200);
    }

    #[test]
    fn fire_does_not_cross_a_puddle_whatever_fuel_lies_in_it() {
        for fuel in [Matter::Oil, Matter::Slime, Matter::Grass] {
            let crossed = |puddle: Option<Vec2>| {
                let mut app = fight();
                let middle = Vec2::new(300.0, 0.0);
                lay(&mut app, fuel, middle, Vec2::new(100.0, 20.0));
                if let Some(half) = puddle {
                    lay(&mut app, Matter::Water, middle, half);
                    lay(&mut app, fuel, middle, half);
                }
                let start = middle - 96.0 * Vec2::X;
                lay(&mut app, Matter::Ember, start, Vec2::new(4.0, 20.0));
                (0..150).any(|_| {
                    run_frames(&mut app, 1);
                    burning_near(&app, 380.0, 20.0) > 0
                })
            };
            assert!(crossed(None), "{fuel:?}");
            assert!(!crossed(Some(Vec2::splat(30.0))), "{fuel:?}");
        }
    }

    #[test]
    fn fire_and_embers_that_fall_into_water_are_ash_at_once() {
        for matter in [Matter::Fire, Matter::Ember] {
            let mut app = fight();
            let at = Vec2::new(300.0, 0.0);
            lay(&mut app, matter, at, Vec2::splat(10.0));
            lay(&mut app, Matter::Water, at, Vec2::splat(10.0));
            lay(&mut app, matter, at, Vec2::splat(10.0));
            run_frames(&mut app, 1);
            assert!(grains(&app).glowing.is_empty(), "{matter:?}");
            let mut lying = app.world_mut().resource_mut::<Grains>();
            let column = lying.lying.column(cell_at(at));
            assert_eq!(column.height(), 3);
            lying.lying.lift(cell_at(at));
            let below = lying.lying.column(cell_at(at)).top().unwrap().matter;
            assert_eq!(below, Matter::Ash);
            assert!(centre_of(cell_at(at)).distance(at) < 2.0);
        }
    }

    #[test]
    fn the_same_flasks_make_the_same_puddle() {
        let puddle = || {
            let mut app = fight();
            cast(
                &mut app,
                &[Spell::DoubleCast, Spell::WaterFlask, Spell::WaterFlask],
                Vec2::ZERO,
                Vec2::X,
            );
            let target = enemy_of_kind(Kind::Brute, WALKER, 100.0, Vec2::new(200.0, 0.0));
            let target = app.world_mut().spawn(target).id();
            run_frames(&mut app, 25);
            let cells = cells_within(Vec2::new(180.0, 0.0), 120.0);
            let wet: Vec<_> = cells
                .map(|(cell, _)| grains(&app).lying.column(cell).is_wet())
                .collect();
            (wet, place(&app, target))
        };
        let first = puddle();
        assert!(first.0.contains(&true));
        assert!(first == puddle());
    }
}
