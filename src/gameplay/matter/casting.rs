//! What spells that are made for matter do to it: the liquids and the embers they leave, the
//! wind that blows everything away, and the frost that freezes water.

use bevy::prelude::*;

use super::{Grains, Matter, Throw, stirring::LEFT_FOR_BLASTS};
use crate::gameplay::{
    Phase, Step,
    arena::Level,
    combat::Radius,
    player::Player,
    projectile::{Projectile, Splash},
    spell::{Liquid, Puddle},
};

const OIL_PER_AREA: f32 = 0.35;
const WATER_PER_AREA: f32 = 0.75;
const OIL_ON_THE_WAY: Trail = Trail {
    matter: Matter::Oil,
    per_unit: 1.2,
    within: 4.0,
};
const EMBERS_ON_THE_WAY: Trail = Trail {
    matter: Matter::Ember,
    per_unit: 0.3,
    within: 2.0,
};
const COLD_STAYS_FOR: f32 = 0.5;
const CLEAR_OF_THE_PLAYER: f32 = 55.0;
const SPILLED_BEYOND: f32 = 125.0;
const NEAREST_SPILL: f32 = 100.0;

pub fn cast(app: &mut App) {
    app.init_resource::<Cold>()
        .add_observer(splash)
        .add_observer(blow_around)
        .add_observer(freeze_around)
        .add_observer(leave_cold.run_if(in_state(Phase::Fighting)))
        .add_systems(Update, (pass_over, freeze_again).chain().in_set(Step::Fire))
        .add_systems(OnExit(Phase::Fighting), |mut cold: ResMut<Cold>| {
            cold.0.clear()
        });
}

#[derive(Resource, Default)]
struct Cold(Vec<ColdPlace>);

struct ColdPlace {
    at: Vec2,
    radius: f32,
    left: f32,
}

struct Trail {
    matter: Matter,
    per_unit: f32,
    within: f32,
}

fn splash(
    splash: On<Splash>,
    players: Query<&Transform, With<Player>>,
    level: Res<Level>,
    mut grains: ResMut<Grains>,
) {
    let Splash {
        at,
        heading,
        puddle: Puddle { of, reach },
    } = *splash;
    let player = players.iter().next().map(|at| at.translation.truncate());
    let (matter, per_area, outward, at) = match of {
        Liquid::Oil => {
            let Some(at) = place_of_oil(at, heading, player, &level) else {
                return;
            };
            (Matter::Oil, OIL_PER_AREA, 1.8, at)
        }
        Liquid::Water => (Matter::Water, WATER_PER_AREA, 0.9, at),
    };
    grains.throw(
        &level,
        Throw {
            matter,
            count: (reach * reach * per_area) as usize,
            from: at,
            within: reach * 0.5,
            push: heading * 60.0,
            outward: reach * outward,
            scatter: reach * 0.9,
            rise: 60.0,
        },
    );
}

fn place_of_oil(at: Vec2, heading: Vec2, player: Option<Vec2>, level: &Level) -> Option<Vec2> {
    let Some(player) = player.filter(|player| player.distance(at) < SPILLED_BEYOND) else {
        return Some(at);
    };
    let away = (at - player).normalize_or(heading);
    let beyond = level.walk(at, player + away * SPILLED_BEYOND, 0.0);
    (beyond.distance(player) >= NEAREST_SPILL).then_some(beyond)
}

fn blow_around(
    added: On<Add<Projectile>>,
    shots: Query<(&Transform, &Projectile)>,
    level: Res<Level>,
    mut grains: ResMut<Grains>,
) {
    if let Ok((at, projectile)) = shots.get(added.entity)
        && projectile.shot().gust > 0.0
    {
        grains.blow_away(&level, at.translation.truncate(), projectile.shot().gust);
    }
}

fn freeze_around(
    added: On<Add<Projectile>>,
    shots: Query<(&Transform, &Radius, &Projectile)>,
    mut grains: ResMut<Grains>,
) {
    if let Ok((at, radius, projectile)) = shots.get(added.entity)
        && projectile.shot().freezes
    {
        let at = at.translation.truncate();
        grains.freeze(at, at, radius.0);
    }
}

fn leave_cold(
    ended: On<Remove<Projectile>>,
    shots: Query<(&Transform, &Radius, &Projectile)>,
    mut cold: ResMut<Cold>,
) {
    if let Ok((at, radius, projectile)) = shots.get(ended.entity)
        && projectile.shot().freezes
    {
        cold.0.push(ColdPlace {
            at: at.translation.truncate(),
            radius: radius.0,
            left: COLD_STAYS_FOR,
        });
    }
}

fn freeze_again(time: Res<Time>, mut cold: ResMut<Cold>, mut grains: ResMut<Grains>) {
    cold.0.retain_mut(|place| {
        place.left -= time.delta_secs();
        if place.left <= 0.0 {
            grains.freeze(place.at, place.at, place.radius);
        }
        place.left > 0.0
    });
}

fn pass_over(
    shots: Query<(&Transform, &Radius, &Projectile)>,
    players: Query<&Transform, With<Player>>,
    level: Res<Level>,
    mut grains: ResMut<Grains>,
) {
    let player = players.iter().next().map(|at| at.translation.truncate());
    for (at, radius, projectile) in &shots {
        let Some(from) = projectile.flown_from() else {
            continue;
        };
        let to = at.translation.truncate();
        let shot = projectile.shot();
        if shot.gust > 0.0 {
            grains.sweep(from, to, radius.0);
        }
        if shot.puddle.is_some_and(|it| it.of == Liquid::Oil) {
            grains.strew(&level, &OIL_ON_THE_WAY, from, to, player);
        }
        if shot.freezes {
            grains.freeze(from, to, radius.0);
        }
        if shot.leaves_embers {
            grains.strew(&level, &EMBERS_ON_THE_WAY, from, to, player);
        }
    }
}

impl Grains {
    fn strew(&mut self, level: &Level, trail: &Trail, from: Vec2, to: Vec2, player: Option<Vec2>) {
        let count = from.distance(to) * trail.per_unit + self.dice.between(0.0, 1.0);
        for _ in 0..count as usize {
            let at = from.lerp(to, self.dice.between(0.0, 1.0));
            if self.room() <= LEFT_FOR_BLASTS {
                return;
            }
            if player.is_some_and(|player| player.distance(at) < CLEAR_OF_THE_PLAYER) {
                continue;
            }
            self.throw(
                level,
                Throw {
                    matter: trail.matter,
                    count: 1,
                    from: at,
                    within: trail.within,
                    push: Vec2::ZERO,
                    outward: 0.0,
                    scatter: 20.0,
                    rise: 40.0,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::time::TimeUpdateStrategy;

    use super::*;
    use crate::gameplay::{
        combat::{CombatPlugin, Health},
        enemy::{Enemy, EnemyPlugin, Kind, enemy_of_kind},
        matter::{
            Grain, MatterPlugin,
            lying::{cells_within, centre_of},
        },
        player::PlayerPlugin,
        projectile::{ProjectilePlugin, release},
        spell::{Spell, next_cast},
        testing::{playing, run_frames},
        wand::{Wand, WandPlugin},
    };

    const STILL: Enemy = Enemy {
        speed: 0.0,
        damage: 0.0,
    };

    fn rules(app: &mut App) {
        app.add_plugins((
            CombatPlugin,
            PlayerPlugin,
            EnemyPlugin,
            ProjectilePlugin,
            MatterPlugin,
        ));
    }

    fn fight() -> App {
        playing(rules)
    }

    fn cast(app: &mut App, spells: &[Spell]) {
        let slots: Vec<_> = spells.iter().copied().map(Some).collect();
        let shots = next_cast(&slots, 0).unwrap().shots;
        let level = Level::default();
        let mut commands = app.world_mut().commands();
        release(shots, Vec2::ZERO, Vec2::X, &level, &mut commands);
    }

    fn hold(app: &mut App, spells: [Option<Spell>; 3]) {
        let mut wands = app.world_mut().query::<&mut Wand>();
        let mut wand = wands.single_mut(app.world_mut()).unwrap();
        for (slot, spell) in spells.into_iter().enumerate() {
            wand.put(slot, spell);
        }
    }

    fn crowd_at(app: &mut App, x: f32) -> Vec<Entity> {
        (-2..=2)
            .map(|row| {
                let at = Vec2::new(x, row as f32 * 26.0);
                let grunt = enemy_of_kind(Kind::Grunt, STILL, 200.0, at);
                app.world_mut().spawn(grunt).id()
            })
            .collect()
    }

    fn grains(app: &App) -> &Grains {
        app.world().resource::<Grains>()
    }

    fn places_of(app: &App, matter: Matter) -> Vec<Vec2> {
        let lying = &grains(app).lying;
        lying
            .cells()
            .filter(|cell| {
                lying
                    .column(*cell)
                    .top()
                    .is_some_and(|it| it.matter == matter)
            })
            .map(centre_of)
            .collect()
    }

    fn lying_within(app: &App, reach: f32) -> usize {
        cells_within(Vec2::ZERO, reach)
            .map(|(cell, _)| grains(app).lying.column(cell).height())
            .sum()
    }

    fn cover(app: &mut App, matter: Matter, reach: f32) {
        let mut grains = app.world_mut().resource_mut::<Grains>();
        for (cell, _) in cells_within(Vec2::ZERO, reach) {
            grains.lying.grow(Grain { matter, shade: 0 }, cell);
        }
    }

    #[test]
    fn oil_flask_fire_trail_and_spark_light_a_lane_from_the_player_to_a_crowd() {
        let mut app = playing((rules, WandPlugin));
        hold(
            &mut app,
            [
                Some(Spell::OilFlask),
                Some(Spell::FireTrail),
                Some(Spell::Spark),
            ],
        );
        let crowd = crowd_at(&mut app, 280.0);
        let mut burnt = [false; 8];
        for _ in 0..50 {
            run_frames(&mut app, 1);
            let mut burning = [false; 8];
            for (at, _) in grains(&app).burning() {
                assert!(at.length() > 35.0, "{at}");
                if at.x < 280.0 && at.y.abs() < 30.0 {
                    burning[((at.x / 35.0).max(0.0) as usize).min(7)] = true;
                }
            }
            if burning[2..].iter().all(|it| *it) {
                burnt = burning;
            }
        }
        assert!(burnt[2..].iter().all(|it| *it), "no lane burnt: {burnt:?}");
        let scorched = crowd.into_iter().filter(|it| {
            app.world()
                .get::<Health>(*it)
                .is_none_or(|it| it.current < 190.0)
        });
        assert!(scorched.count() >= 3);
    }

    #[test]
    fn a_crowd_that_walks_up_burns_and_the_player_who_lit_it_does_not() {
        for health in [20.0, 40.0, 80.0] {
            let mut app = playing((rules, WandPlugin));
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
                1.0 / 60.0,
            )));
            hold(
                &mut app,
                [
                    Some(Spell::OilFlask),
                    Some(Spell::FireTrail),
                    Some(Spell::Spark),
                ],
            );
            let walker = Enemy {
                speed: 90.0,
                damage: 0.0,
            };
            for place in 0..12 {
                let at = Vec2::new(150.0 + 30.0 * place as f32, 0.0);
                app.world_mut()
                    .spawn(enemy_of_kind(Kind::Grunt, walker, health, at));
            }
            let mut burnt = 0;
            for _ in 0..600 {
                run_frames(&mut app, 1);
                burnt = burnt.max(grains(&app).burning().count());
            }
            let mut players = app.world_mut().query_filtered::<&Health, With<Player>>();
            let player = players.single(app.world()).unwrap();
            assert_eq!(player.current, player.max, "grunts with {health}");
            assert!(burnt > 200, "{burnt}");
        }
    }

    #[test]
    fn a_flask_that_hits_beside_the_player_spills_beyond_or_not_at_all_before_a_wall() {
        let walled = Level::with_a_wall_from_100_to_160_open_around_y_250;
        for (level, spills) in [(Level::default(), true), (walled(), false)] {
            let mut app = fight();
            app.insert_resource(level);
            let (at, heading) = (Vec2::new(30.0, 0.0), Vec2::X);
            app.world_mut().trigger(Splash {
                at,
                heading,
                puddle: Puddle {
                    of: Liquid::Oil,
                    reach: 45.0,
                },
            });
            run_frames(&mut app, 20);
            let oil = places_of(&app, Matter::Oil);
            assert_eq!(oil.len() > 300, spills, "{}", oil.len());
            assert!(oil.iter().all(|at| at.length() > 35.0));
        }
    }

    #[test]
    fn a_gust_clears_the_ground_around_the_player_of_everything() {
        for matter in Matter::ALL {
            let mut app = fight();
            cover(&mut app, matter, 110.0);
            let before = lying_within(&app, 65.0);
            cast(&mut app, &[Spell::Gust]);
            run_frames(&mut app, 30);
            let left = lying_within(&app, 65.0);
            assert!(left * 10 < before, "{matter:?}: {left} of {before}");
        }
    }

    #[test]
    fn a_gust_sweeps_a_lane_where_it_flies() {
        let mut app = fight();
        let lane = |app: &App| {
            let places = places_of(app, Matter::Slime);
            places.iter().filter(|at| at.y.abs() < 15.0).count()
        };
        let mut all = app.world_mut().resource_mut::<Grains>();
        for (cell, _) in cells_within(Vec2::new(250.0, 0.0), 60.0) {
            let matter = Matter::Slime;
            all.lying.grow(Grain { matter, shade: 0 }, cell);
        }
        let before = lane(&app);
        cast(&mut app, &[Spell::Gust]);
        run_frames(&mut app, 30);
        let left = places_of(&app, Matter::Slime);
        let left = left
            .iter()
            .filter(|at| at.y.abs() < 15.0 && at.x < 310.0)
            .count();
        assert!(left * 5 < before, "{left} of {before}");
    }

    #[test]
    fn a_flask_leaves_a_puddle_where_it_hits_and_a_thin_lane_up_to_it() {
        let mut app = fight();
        crowd_at(&mut app, 280.0);
        cast(&mut app, &[Spell::OilFlask]);
        run_frames(&mut app, 20);
        let oil = places_of(&app, Matter::Oil);
        let near = |x: f32| {
            let near = oil
                .iter()
                .filter(|at| at.distance(Vec2::new(x, 0.0)) < 25.0);
            near.count()
        };
        assert!(near(265.0) > 150, "{}", near(265.0));
        assert!((20..near(265.0)).contains(&near(140.0)), "{}", near(140.0));
        assert!(oil.iter().all(|at| at.length() > 35.0));
    }

    #[test]
    fn a_fire_trail_behind_a_gust_stays_behind_it() {
        let mut app = fight();
        cast(&mut app, &[Spell::FireTrail, Spell::Gust]);
        run_frames(&mut app, 12);
        let embers = places_of(&app, Matter::Ember);
        assert!(embers.len() > 40, "{}", embers.len());
        assert!(embers.iter().any(|at| at.x < 150.0));
    }

    #[test]
    fn a_wand_of_water_flask_and_frost_shard_holds_most_of_a_crowd_that_walks_up() {
        let mut app = playing((rules, WandPlugin));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            1.0 / 60.0,
        )));
        hold(
            &mut app,
            [Some(Spell::WaterFlask), Some(Spell::FrostShard), None],
        );
        let walker = Enemy {
            speed: 60.0,
            damage: 0.0,
        };
        for place in 0..9 {
            let at = Vec2::new(
                280.0 + 26.0 * (place / 3) as f32,
                26.0 * (place % 3) as f32 - 26.0,
            );
            app.world_mut()
                .spawn(enemy_of_kind(Kind::Grunt, walker, 200.0, at));
        }
        let mut most_held = 0;
        for _ in 0..240 {
            run_frames(&mut app, 1);
            let mut crowd = app.world_mut().query::<&Enemy>();
            let held = crowd.iter(app.world()).filter(|it| it.speed == 0.0).count();
            most_held = most_held.max(held);
        }
        assert!(most_held >= 6, "{most_held}");
    }
}
