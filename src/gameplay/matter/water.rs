//! What water and ice on the ground do to those who stand in them.

use std::f32::consts::TAU;

use bevy::prelude::*;

use super::{Grains, PlayerFeels, lying::cell_at};
use crate::gameplay::{
    Phase, Step,
    boss::Boss,
    combat::Radius,
    enemy::{Enemy, Sliding, WalkedFrom},
    player::{Hindered, Pace, Player, Stats},
};

const SPEED_KEPT: f32 = 0.5;
const HELD_FOR: f32 = 2.0;
const PLACES_UNDER_A_BODY: usize = 24;
const LEAST_PLACES: usize = 6;
pub const FOOT: f32 = 0.8;
const GOLDEN_TURN: f32 = 0.381_966;

pub fn wade(app: &mut App) {
    app.add_systems(
        Update,
        (slow_or_hold, let_slide).chain().in_set(Step::Collide),
    )
    .add_systems(OnExit(Phase::Fighting), free_player);
}

#[derive(Component)]
struct Hampered {
    own_speed: f32,
    held_for: f32,
}

fn slow_or_hold(
    time: Res<Time>,
    mut grains: ResMut<Grains>,
    mut enemies: Query<(
        Entity,
        &Transform,
        &Radius,
        &mut Enemy,
        Option<&mut Hampered>,
        Has<Boss>,
    )>,
    feels: Res<PlayerFeels>,
    players: Query<(Entity, &Transform, &Radius, Option<&Hindered>), With<Player>>,
    mut commands: Commands,
) {
    for player in &players {
        hinder(player, *feels, &grains, time.delta_secs(), &mut commands);
    }
    for (entity, at, radius, mut enemy, hampered, is_boss) in &mut enemies {
        let at = at.translation.truncate();
        let (own_speed, held_for) = hampered
            .as_ref()
            .map_or((enemy.speed, 0.0), |it| (it.own_speed, it.held_for));
        let is_caught = !is_boss && grains.has_just_caught(at, radius.0);
        let held_for = if is_caught {
            HELD_FOR
        } else {
            (held_for - time.delta_secs()).max(0.0)
        };
        let is_held = held_for > 0.0;
        if !is_held && !grains.wets(at, radius.0) {
            if hampered.is_some() {
                enemy.speed = own_speed;
                commands.entity(entity).try_remove::<Hampered>();
            }
            continue;
        }
        enemy.speed = own_speed * if is_held { 0.0 } else { SPEED_KEPT };
        let now = Hampered {
            own_speed,
            held_for,
        };
        match hampered {
            Some(mut hampered) => *hampered = now,
            None => {
                commands.entity(entity).try_insert(now);
            }
        }
    }
    grains.just_frozen.clear();
}

fn hinder(
    (entity, at, radius, hindered): (Entity, &Transform, &Radius, Option<&Hindered>),
    feels: PlayerFeels,
    grains: &Grains,
    seconds: f32,
    commands: &mut Commands,
) {
    let at = at.translation.truncate();
    let held_for = if feels.ice && grains.has_just_caught(at, radius.0) {
        HELD_FOR
    } else {
        (hindered.map_or(0.0, |it| it.held_for) - seconds).max(0.0)
    };
    let speed_kept = if held_for > 0.0 {
        0.0
    } else if feels.water && grains.wets(at, radius.0) {
        SPEED_KEPT
    } else {
        if hindered.is_some() {
            commands.entity(entity).remove::<Hindered>();
        }
        return;
    };
    commands.entity(entity).insert(Hindered {
        speed_kept,
        held_for,
    });
}

fn free_player(player: Single<Entity, With<Player>>, mut commands: Commands) {
    commands.entity(*player).try_remove::<(Hindered, Sliding)>();
}

impl Grains {
    fn has_just_caught(&self, at: Vec2, radius: f32) -> bool {
        !self.just_frozen.is_empty()
            && stands_in(at, radius, |cell| self.just_frozen.contains(&cell))
    }

    fn wets(&self, at: Vec2, radius: f32) -> bool {
        stands_in(at, radius, |cell| self.lying.column(cell).is_wet())
    }

    fn is_icy_under(&self, at: Vec2, radius: f32) -> bool {
        stands_in(at, radius, |cell| self.lying.column(cell).is_icy())
    }
}

fn let_slide(
    time: Res<Time>,
    grains: Res<Grains>,
    enemies: Query<(
        Entity,
        &Transform,
        &WalkedFrom,
        &Radius,
        &Enemy,
        Has<Sliding>,
        Option<&Boss>,
    )>,
    feels: Res<PlayerFeels>,
    players: Query<
        (
            Entity,
            &Transform,
            &Pace,
            &Radius,
            &Stats,
            Has<Sliding>,
            Option<&Hindered>,
        ),
        With<Player>,
    >,
    mut commands: Commands,
) {
    let mut slide_on = |entity, slides: bool, is_on_ice: bool, velocity: Vec2, speed| {
        if is_on_ice && !slides {
            commands
                .entity(entity)
                .try_insert(Sliding(velocity.clamp_length_max(speed)));
        } else if slides && !is_on_ice {
            commands.entity(entity).try_remove::<Sliding>();
        }
    };
    for (entity, at, pace, radius, stats, slides, hindered) in &players {
        let at = at.translation.truncate();
        let is_held = hindered.is_some_and(|it| it.held_for > 0.0);
        let is_on_ice = feels.ice && !is_held && grains.is_icy_under(at, radius.0);
        slide_on(entity, slides, is_on_ice, pace.0, stats.speed);
    }
    for (entity, at, walked_from, radius, enemy, slides, boss) in &enemies {
        let at = at.translation.truncate();
        let is_held = enemy.speed <= 0.0;
        let is_charging = boss.is_some_and(|boss| boss.charge().is_some());
        let is_on_ice = !is_held && !is_charging && grains.is_icy_under(at, radius.0);
        let velocity = (at - walked_from.0) / time.delta_secs().max(f32::EPSILON);
        slide_on(entity, slides, is_on_ice, velocity, enemy.speed);
    }
}

/// Whether enough of the ground under a body's feet is what `is_it` asks for.
pub fn stands_in(at: Vec2, radius: f32, is_it: impl Fn(IVec2) -> bool) -> bool {
    let places = (0..PLACES_UNDER_A_BODY)
        .map(|place| {
            let out = ((place as f32 + 0.5) / PLACES_UNDER_A_BODY as f32).sqrt();
            let turn = place as f32 * GOLDEN_TURN * TAU;
            at + Vec2::from_angle(turn) * out * radius * FOOT
        })
        .filter(|place| is_it(cell_at(*place)));
    places.take(LEAST_PLACES).count() == LEAST_PLACES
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
        player::PlayerPlugin,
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

    fn freeze_at(app: &mut App, at: Vec2) {
        let mut grains = app.world_mut().resource_mut::<Grains>();
        grains.freeze(at, at, 10.0);
    }

    fn icy_within(app: &App, at: Vec2, reach: f32) -> f32 {
        let cells: Vec<_> = cells_within(at, reach).collect();
        let icy = cells
            .iter()
            .filter(|(cell, _)| grains(app).lying.column(*cell).is_icy());
        icy.count() as f32 / cells.len() as f32
    }

    fn step(app: &mut App, entity: Entity) -> Vec2 {
        let from = place(app, entity);
        run_frames(app, 1);
        place(app, entity) - from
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
    fn the_player_walks_through_water_and_over_ice_as_over_ground() {
        let way = |ground: Option<Matter>, freezes: bool| {
            let mut app = fight();
            if let Some(matter) = ground {
                lay(&mut app, matter, Vec2::ZERO, Vec2::splat(200.0));
            }
            if freezes {
                freeze_at(&mut app, Vec2::ZERO);
            }
            let player = player(&mut app);
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.press(KeyCode::KeyD);
            run_frames(&mut app, 5);
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.release(KeyCode::KeyD);
            run_frames(&mut app, 3);
            place(&app, player).x
        };
        let dry = way(None, false);
        assert!(dry > 50.0);
        assert_eq!(way(Some(Matter::Water), false), dry);
        assert_eq!(way(Some(Matter::Water), true), dry);
        assert_eq!(way(Some(Matter::Ice), false), dry);
    }

    fn fight_on(ground: Option<Matter>, feels: PlayerFeels) -> App {
        let mut app = fight();
        app.insert_resource(feels);
        if let Some(matter) = ground {
            lay(&mut app, matter, Vec2::ZERO, Vec2::splat(200.0));
        }
        app
    }

    fn walk_right(app: &mut App, frames: usize) -> Vec<f32> {
        let player = player(app);
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(KeyCode::KeyD);
        (0..frames).map(|_| step(app, player).x / FRAME).collect()
    }

    const WATER: PlayerFeels = PlayerFeels {
        water: true,
        ice: false,
        lightning: false,
        steam: false,
    };
    const ICE: PlayerFeels = PlayerFeels {
        water: false,
        ice: true,
        lightning: false,
        steam: false,
    };

    #[test]
    fn a_player_who_feels_water_wades_and_walks_on_at_their_own_speed_also_a_new_one() {
        let mut app = fight_on(None, WATER);
        lay(&mut app, Matter::Water, Vec2::ZERO, Vec2::splat(40.0));
        run_frames(&mut app, 1);
        let own = Stats::default().speed;
        let wading = walk_right(&mut app, 2);
        assert!((wading[1] - own * SPEED_KEPT).abs() < 0.1, "{wading:?}");
        let player = player(&mut app);
        app.world_mut().get_mut::<Stats>(player).unwrap().speed = 2.0 * own;
        let beyond = walk_right(&mut app, 5);
        assert!((beyond[4] - 2.0 * own).abs() < 0.1, "{beyond:?}");
    }

    #[test]
    fn a_player_who_feels_ice_is_held_where_water_freezes_and_slides_once_let_go() {
        let mut app = fight_on(Some(Matter::Water), ICE);
        let own = Stats::default().speed;
        freeze_at(&mut app, Vec2::ZERO);
        run_frames(&mut app, 1);
        let held = walk_right(&mut app, (HELD_FOR / FRAME) as usize - 1);
        assert!(held.iter().all(|speed| *speed == 0.0), "{held:?}");
        let sliding = walk_right(&mut app, 6);
        assert!(sliding[5] > 0.0 && sliding[5] < 0.7 * own, "{sliding:?}");
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::KeyD);
        let player = player(&mut app);
        let way = step(&mut app, player).x;
        assert!(way > 0.5 * sliding[5] * FRAME, "{way}");
    }

    #[test]
    fn water_and_ice_are_felt_each_for_itself() {
        let own = Stats::default().speed;
        let mut app = fight_on(Some(Matter::Water), ICE);
        run_frames(&mut app, 1);
        assert!((walk_right(&mut app, 2)[1] - own).abs() < 0.1);
        let mut app = fight_on(Some(Matter::Water), WATER);
        freeze_at(&mut app, Vec2::ZERO);
        run_frames(&mut app, 1);
        assert!((walk_right(&mut app, 2)[1] - own).abs() < 0.1);
    }

    #[test]
    fn what_held_the_player_ends_with_the_fight() {
        let mut app = fight_on(Some(Matter::Water), ICE);
        freeze_at(&mut app, Vec2::ZERO);
        run_frames(&mut app, 1);
        let player = player(&mut app);
        assert!(app.world().get::<Hindered>(player).is_some());
        let mut next = app.world_mut().resource_mut::<NextState<Phase>>();
        next.set(Phase::Break);
        run_frames(&mut app, 1);
        assert!(app.world().get::<Hindered>(player).is_none());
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
    fn fire_and_embers_that_fall_into_water_are_ash_at_once_and_the_water_is_gone() {
        for matter in [Matter::Fire, Matter::Ember] {
            let mut app = fight();
            let at = Vec2::new(300.0, 0.0);
            lay(&mut app, matter, at, Vec2::splat(10.0));
            lay(&mut app, Matter::Water, at, Vec2::splat(10.0));
            lay(&mut app, matter, at, Vec2::splat(10.0));
            run_frames(&mut app, 1);
            assert!(grains(&app).glowing.is_empty(), "{matter:?}");
            let column = grains(&app).lying.column(cell_at(at));
            assert_eq!(column.height(), 2);
            assert_eq!(column.top().unwrap().matter, Matter::Ash);
            assert!(centre_of(cell_at(at)).distance(at) < 2.0);
        }
    }

    #[test]
    fn the_same_flasks_and_shard_make_the_same_ice() {
        let puddle = || {
            let mut app = fight();
            cast(
                &mut app,
                &[
                    Spell::TripleCast,
                    Spell::WaterFlask,
                    Spell::WaterFlask,
                    Spell::FrostShard,
                ],
                Vec2::ZERO,
                Vec2::X,
            );
            let target = enemy_of_kind(Kind::Brute, WALKER, 100.0, Vec2::new(200.0, 0.0));
            let target = app.world_mut().spawn(target).id();
            run_frames(&mut app, 25);
            let cells = cells_within(Vec2::new(180.0, 0.0), 120.0);
            let wet: Vec<_> = cells
                .map(|(cell, _)| grains(&app).lying.column(cell).top().map(|it| it.matter))
                .collect();
            (wet, place(&app, target))
        };
        let first = puddle();
        assert!(first.0.contains(&Some(Matter::Ice)));
        assert!(first == puddle());
    }

    #[test]
    fn a_frost_shard_stops_a_crowd_in_a_puddle_and_not_on_dry_ground() {
        let walked = |first: &[Spell]| {
            let mut app = fight();
            let crowd = [-26.0, 0.0, 26.0].map(|y| {
                [240.0, 266.0].map(|x| {
                    let grunt = enemy_of_kind(Kind::Grunt, WALKER, 100.0, Vec2::new(x, y));
                    app.world_mut().spawn(grunt).id()
                })
            });
            for spells in [first, &[Spell::FrostShard]] {
                if !spells.is_empty() {
                    cast(&mut app, spells, Vec2::new(60.0, 0.0), Vec2::X);
                }
                run_frames(&mut app, 8);
            }
            let crowd = crowd.as_flattened();
            let before: Vec<_> = crowd.iter().map(|it| place(&app, *it)).collect();
            run_frames(&mut app, 12);
            let ways = crowd.iter().zip(before);
            ways.map(|(it, from)| place(&app, *it).distance(from))
                .collect::<Vec<_>>()
        };
        let held = walked(&[Spell::WaterFlask]);
        assert!(held.iter().all(|way| *way < 2.0), "{held:?}");
        let free = walked(&[]);
        assert!(free.iter().all(|way| *way > 50.0), "{free:?}");
    }

    #[test]
    fn whoever_stands_in_freezing_water_is_held_for_a_moment_and_then_gets_going_slowly() {
        for kind in [Kind::Grunt, Kind::Runner, Kind::Brute, Kind::Spitter] {
            let mut app = fight();
            let start = Vec2::new(500.0, 0.0);
            let enemy = enemy_of_kind(kind, WALKER, 100.0, start);
            let enemy = app.world_mut().spawn(enemy).id();
            lay(&mut app, Matter::Water, start, Vec2::splat(60.0));
            run_frames(&mut app, 2);
            freeze_at(&mut app, start);
            run_frames(&mut app, 1);
            let held = (0..).take_while(|_| step(&mut app, enemy) == Vec2::ZERO);
            let held = held.count() as f32 * FRAME;
            assert!((held - HELD_FOR).abs() < 2.5 * FRAME, "{kind:?} {held}");
            let own = WALKER.speed * kind.traits().speed * FRAME;
            let slow = step(&mut app, enemy).length();
            assert!(slow > 0.0 && slow < 0.4 * own, "{kind:?} {slow} {own}");
            run_frames(&mut app, 15);
            assert!(step(&mut app, enemy).length() > 0.7 * own, "{kind:?}");
        }
    }

    #[test]
    fn ice_holds_neither_the_boss_nor_who_walks_onto_it_later() {
        for is_boss in [true, false] {
            let mut app = fight();
            app.insert_resource(Level::for_boss(1));
            let start = Vec2::new(480.0, 0.0);
            let enemy = if is_boss {
                app.world_mut().spawn(boss(WALKER, 1000.0, start)).id()
            } else {
                let grunt = enemy_of_kind(Kind::Grunt, WALKER, 100.0, start + 90.0 * Vec2::X);
                app.world_mut().spawn(grunt).id()
            };
            lay(&mut app, Matter::Water, start, Vec2::splat(50.0));
            run_frames(&mut app, 2);
            freeze_at(&mut app, start);
            for _ in 0..20 {
                assert!(step(&mut app, enemy).x < 0.0, "{is_boss}");
            }
        }
    }

    #[test]
    fn who_turns_on_ice_slides_on_in_the_old_direction() {
        for is_boss in [false, true] {
            let turns_after = |ground: Option<Matter>| {
                let mut app = fight();
                app.insert_resource(Level::for_boss(1));
                let start = Vec2::new(350.0, 0.0);
                let enemy = if is_boss {
                    app.world_mut().spawn(boss(WALKER, 1000.0, start)).id()
                } else {
                    let grunt = enemy_of_kind(Kind::Grunt, WALKER, 100.0, start);
                    app.world_mut().spawn(grunt).id()
                };
                if let Some(matter) = ground {
                    lay(&mut app, matter, start, Vec2::splat(150.0));
                }
                run_frames(&mut app, 8);
                assert!(step(&mut app, enemy).x < 0.0);
                let player = player(&mut app);
                let mut at = app.world_mut().get_mut::<Transform>(player).unwrap();
                at.translation.x = 700.0;
                (0..).take_while(|_| step(&mut app, enemy).x < 0.0).count()
            };
            assert_eq!(turns_after(None), 0, "{is_boss}");
            let slides = turns_after(Some(Matter::Ice));
            assert!((3..12).contains(&slides), "{is_boss} {slides}");
        }
    }

    #[test]
    fn a_frost_shard_freezes_the_puddle_it_flies_over_and_no_other() {
        let mut app = fight();
        let [below, apart] = [Vec2::new(200.0, 20.0), Vec2::new(200.0, -80.0)];
        for at in [below, apart] {
            lay(&mut app, Matter::Water, at, Vec2::splat(30.0));
        }
        cast(&mut app, &[Spell::FrostShard], Vec2::ZERO, Vec2::X);
        run_frames(&mut app, 8);
        assert!(icy_within(&app, below, 28.0) > 0.99);
        assert_eq!(wet_within(&app, apart, 28.0), 1.0);
    }

    #[test]
    fn a_frost_shard_released_by_a_trigger_freezes_where_it_starts() {
        let mut app = fight();
        let at = Vec2::new(200.0, 0.0);
        lay(&mut app, Matter::Water, at, Vec2::splat(30.0));
        let brute = enemy_of_kind(Kind::Brute, WALKER, 1000.0, at);
        app.world_mut().spawn(brute);
        let wand = [Spell::TriggerSpark, Spell::FrostShard];
        cast(&mut app, &wand, Vec2::new(60.0, 0.0), Vec2::X);
        run_frames(&mut app, 4);
        assert!(icy_within(&app, at, 28.0) > 0.99);
    }

    #[test]
    fn ice_thaws_to_water_by_itself_and_is_gone_at_once_where_fire_reaches_it() {
        let mut app = fight();
        let at = Vec2::new(300.0, 0.0);
        lay(&mut app, Matter::Water, at, Vec2::splat(30.0));
        freeze_at(&mut app, at);
        run_frames(&mut app, 30);
        assert!(icy_within(&app, at, 28.0) > 0.99);
        lay(&mut app, Matter::Ember, at, Vec2::splat(10.0));
        run_frames(&mut app, 1);
        assert_eq!(icy_within(&app, at, 8.0), 0.0);
        assert_eq!(wet_within(&app, at, 8.0), 0.0);
        assert!(grains(&app).glowing.is_empty());
        assert!(icy_within(&app, at + 20.0 * Vec2::X, 6.0) > 0.99);
        run_frames(&mut app, 35);
        assert_eq!(wet_within(&app, at + 20.0 * Vec2::X, 6.0), 1.0);
    }

    #[test]
    fn fire_beside_ice_eats_into_its_rim_and_does_not_cross_it() {
        let mut app = fight();
        let at = Vec2::new(300.0, 0.0);
        lay(&mut app, Matter::Oil, at, Vec2::new(100.0, 20.0));
        lay(&mut app, Matter::Water, at, Vec2::splat(30.0));
        freeze_at(&mut app, at);
        let start = at - 50.0 * Vec2::X;
        lay(&mut app, Matter::Ember, start, Vec2::new(4.0, 20.0));
        let rim = at - 28.0 * Vec2::X;
        assert!(icy_within(&app, rim, 2.0) > 0.99);
        for _ in 0..40 {
            run_frames(&mut app, 1);
            assert_eq!(burning_near(&app, 380.0, 20.0), 0);
        }
        assert_eq!(icy_within(&app, rim, 2.0), 0.0);
    }
}
