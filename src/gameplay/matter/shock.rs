//! How lightning runs through water, and whom it hurts there.

use bevy::{ecs::system::SystemParam, platform::collections::HashSet, prelude::*};

use super::{
    Grains, PlayerFeels,
    lying::{cells_along, cells_within},
    water::{FOOT, stands_in},
};
use crate::gameplay::{
    Pause, Phase, Step,
    combat::{Hit, Radius},
    enemy::Enemy,
    player::Player,
    projectile::{Projectile, Struck},
};

const CHARGE_STAYS_FOR: f32 = 0.5;

pub fn shock(app: &mut App) {
    app.init_resource::<LeftCharges>()
        .add_observer(charge)
        .add_observer(shock_through_a_body)
        .add_observer(leave_charge.run_if(in_state(Phase::Fighting)))
        .add_systems(
            Update,
            (shock_on_the_way, shock_again)
                .chain()
                .after(Step::Collide)
                .run_if(in_state(Pause::Running)),
        )
        .add_systems(OnExit(Phase::Fighting), |mut left: ResMut<LeftCharges>| {
            left.0.clear()
        });
}

/// Triggered when lightning runs through a puddle.
#[derive(Event)]
pub struct Shocked {
    /// The cells of the puddle in the order the lightning reaches them, each with the steps it
    /// takes to there.
    pub puddle: Vec<(IVec2, usize)>,
}

#[derive(Component, Clone)]
struct Charge {
    damage: f32,
    spent_on: HashSet<IVec2>,
}

#[derive(Resource, Default)]
struct LeftCharges(Vec<LeftCharge>);

struct LeftCharge {
    at: Vec2,
    radius: f32,
    charge: Charge,
    left: f32,
}

#[derive(SystemParam)]
struct Waters<'w, 's> {
    grains: Res<'w, Grains>,
    feels: Res<'w, PlayerFeels>,
    enemies: Query<'w, 's, (Entity, &'static Transform, &'static Radius), With<Enemy>>,
    players: Query<'w, 's, (Entity, &'static Transform, &'static Radius), With<Player>>,
    commands: Commands<'w, 's>,
}

impl Waters<'_, '_> {
    fn shock(&mut self, charge: &mut Charge, from: impl Iterator<Item = IVec2>) {
        let unspent = from.filter(|cell| !charge.spent_on.contains(cell));
        let reached = self.grains.lying.water_joined_to(unspent, |_| true);
        let puddle: HashSet<IVec2> = reached.iter().map(|(cell, _)| *cell).collect();
        let is_known = !puddle.is_disjoint(&charge.spent_on);
        charge.spent_on.extend(&puddle);
        if puddle.is_empty() || is_known {
            return;
        }
        let players = self.players.iter().filter(|_| self.feels.lightning);
        for (entity, at, radius) in self.enemies.iter().chain(players) {
            let at = at.translation.truncate();
            if stands_in(at, radius.0, |cell| puddle.contains(&cell)) {
                let damage = charge.damage;
                self.commands.trigger(Hit { entity, damage });
            }
        }
        self.commands.trigger(Shocked { puddle: reached });
    }
}

fn charge(
    added: On<Add<Projectile>>,
    shots: Query<(&Transform, &Radius, &Projectile)>,
    mut waters: Waters,
) {
    let Ok((at, radius, projectile)) = shots.get(added.entity) else {
        return;
    };
    if !projectile.shot().shocks {
        return;
    }
    let mut charge = Charge {
        damage: projectile.shot().damage,
        spent_on: HashSet::default(),
    };
    let at = at.translation.truncate();
    waters.shock(&mut charge, cells_along(at, at, radius.0));
    waters.commands.entity(added.entity).try_insert(charge);
}

fn shock_through_a_body(struck: On<Struck>, mut charges: Query<&mut Charge>, mut waters: Waters) {
    let Ok(mut charge) = charges.get_mut(struck.shot) else {
        return;
    };
    let Ok((_, at, radius)) = waters.enemies.get(struck.body) else {
        return;
    };
    let (at, radius) = (at.translation.truncate(), radius.0);
    let is_wet = |cell: IVec2| waters.grains.lying.column(cell).is_wet();
    if stands_in(at, radius, is_wet) {
        let under_it = cells_within(at, radius * FOOT).map(|(cell, _)| cell);
        waters.shock(&mut charge, under_it);
    }
}

fn shock_on_the_way(
    mut shots: Query<(&Transform, &Radius, &Projectile, &mut Charge)>,
    mut waters: Waters,
) {
    for (at, radius, projectile, mut charge) in &mut shots {
        if let Some(from) = projectile.flown_from() {
            let to = at.translation.truncate();
            waters.shock(&mut charge, cells_along(from, to, radius.0));
        }
    }
}

fn leave_charge(
    ended: On<Remove<Projectile>>,
    shots: Query<(&Transform, &Radius, &Projectile, &Charge)>,
    mut left: ResMut<LeftCharges>,
    mut waters: Waters,
) {
    let Ok((at, radius, projectile, charge)) = shots.get(ended.entity) else {
        return;
    };
    let mut charge = charge.clone();
    let at = at.translation.truncate();
    let from = projectile.flown_from().unwrap_or(at);
    waters.shock(&mut charge, cells_along(from, at, radius.0));
    left.0.push(LeftCharge {
        at,
        radius: radius.0,
        charge,
        left: CHARGE_STAYS_FOR,
    });
}

fn shock_again(time: Res<Time>, mut left: ResMut<LeftCharges>, mut waters: Waters) {
    left.0.retain_mut(|it| {
        it.left -= time.delta_secs();
        if it.left <= 0.0 {
            waters.shock(&mut it.charge, cells_along(it.at, it.at, it.radius));
        }
        it.left > 0.0
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        arena::Level,
        boss::{BossPlugin, boss},
        combat::{CombatPlugin, Health},
        enemy::{EnemyPlugin, Kind, enemy_of_kind},
        matter::{Grain, Matter, MatterPlugin},
        player::PlayerPlugin,
        projectile::{ProjectilePlugin, release},
        spell::{Spell, next_cast},
        testing::{playing, run_frames},
    };

    const STILL: Enemy = Enemy {
        speed: 0.0,
        damage: 0.0,
    };
    const POOL: Vec2 = Vec2::new(300.0, 0.0);
    const DAMAGE: f32 = 8.0;

    #[derive(Resource, Default)]
    struct Shocks(usize);

    fn fight() -> App {
        let mut app = playing((
            CombatPlugin,
            PlayerPlugin,
            EnemyPlugin,
            BossPlugin,
            ProjectilePlugin,
            MatterPlugin,
        ));
        app.init_resource::<Shocks>()
            .add_observer(|_: On<Shocked>, mut shocks: ResMut<Shocks>| shocks.0 += 1);
        app
    }

    fn lay(app: &mut App, matter: Matter, at: Vec2, half: Vec2) {
        let mut grains = app.world_mut().resource_mut::<Grains>();
        let cells = cells_within(at, half.length());
        for (cell, _) in cells.filter(|(_, off)| off.abs().cmplt(half).all()) {
            grains.lying.grow(Grain { matter, shade: 0 }, cell);
        }
    }

    fn grunt(app: &mut App, at: Vec2) -> Entity {
        let grunt = enemy_of_kind(Kind::Grunt, STILL, 500.0, at);
        app.world_mut().spawn(grunt).id()
    }

    fn cast(app: &mut App, spells: &[Spell], from: Vec2) {
        let slots: Vec<_> = spells.iter().copied().map(Some).collect();
        let shots = next_cast(&slots, 0).unwrap().shots;
        let commands = &mut app.world_mut().commands();
        release(shots, from, Vec2::X, &Level::default(), commands);
    }

    fn lost(app: &App, entity: Entity) -> f32 {
        let health = app.world().get::<Health>(entity).unwrap();
        health.max - health.current
    }

    #[test]
    fn one_bolt_hurts_three_in_a_puddle_and_none_on_dry_ground_or_in_another_puddle() {
        let mut app = fight();
        lay(&mut app, Matter::Water, POOL, Vec2::new(60.0, 50.0));
        let elsewhere = POOL + Vec2::new(0.0, 140.0);
        lay(&mut app, Matter::Water, elsewhere, Vec2::splat(40.0));
        let in_it = [-30.0, 0.0, 30.0].map(|y| grunt(&mut app, POOL + Vec2::new(0.0, y)));
        let on_dry_ground = grunt(&mut app, POOL - Vec2::new(0.0, 90.0));
        let in_another = grunt(&mut app, elsewhere);
        cast(&mut app, &[Spell::Lightning], Vec2::ZERO);
        run_frames(&mut app, 15);
        assert_eq!(
            in_it.map(|it| lost(&app, it)),
            [DAMAGE, 2.0 * DAMAGE, DAMAGE]
        );
        assert_eq!(lost(&app, on_dry_ground), 0.0);
        assert_eq!(lost(&app, in_another), 0.0);
    }

    #[test]
    fn on_dry_ground_it_hurts_only_what_it_hits_also_before_a_puddle() {
        let mut app = fight();
        let first = grunt(&mut app, Vec2::new(200.0, 0.0));
        let beside = grunt(&mut app, Vec2::new(200.0, 30.0));
        lay(&mut app, Matter::Water, POOL, Vec2::splat(50.0));
        let behind = grunt(&mut app, POOL);
        cast(&mut app, &[Spell::Lightning], Vec2::ZERO);
        run_frames(&mut app, 15);
        let lost = [first, beside, behind].map(|it| lost(&app, it));
        assert_eq!(lost, [DAMAGE, 0.0, 0.0]);
    }

    #[test]
    fn a_body_hit_at_the_rim_leads_it_into_the_water_also_when_it_dies_of_it() {
        let mut app = fight();
        let corner = POOL - Vec2::new(4.0, 0.0);
        lay(
            &mut app,
            Matter::Water,
            POOL + 60.0 * Vec2::X,
            Vec2::new(64.0, 30.0),
        );
        let weak = enemy_of_kind(Kind::Grunt, STILL, 1.0, corner);
        let weak = app.world_mut().spawn(weak).id();
        let behind = grunt(&mut app, POOL + 80.0 * Vec2::X);
        cast(&mut app, &[Spell::Lightning], Vec2::ZERO);
        run_frames(&mut app, 15);
        assert!(app.world().get_entity(weak).is_err());
        assert_eq!(lost(&app, behind), DAMAGE);
    }

    #[test]
    fn ice_does_not_conduct_and_parts_water() {
        let mut app = fight();
        let [near, far] = [POOL, POOL + 120.0 * Vec2::X];
        lay(&mut app, Matter::Water, near, Vec2::splat(30.0));
        lay(
            &mut app,
            Matter::Ice,
            POOL + 60.0 * Vec2::X,
            Vec2::splat(30.0),
        );
        lay(&mut app, Matter::Water, far, Vec2::splat(30.0));
        let bodies =
            [near, POOL + 60.0 * Vec2::X, far].map(|at| grunt(&mut app, at + 15.0 * Vec2::Y));
        cast(&mut app, &[Spell::Lightning], POOL - 60.0 * Vec2::X);
        run_frames(&mut app, 1);
        let lost = bodies.map(|it| lost(&app, it));
        assert!(lost[0] >= DAMAGE, "{lost:?}");
        assert_eq!(lost[2], 0.0);
        assert!(lost[1] <= DAMAGE, "{lost:?}");
    }

    #[test]
    fn a_shot_over_ice_alone_shocks_nobody() {
        let mut app = fight();
        lay(&mut app, Matter::Ice, POOL, Vec2::splat(60.0));
        let bodies = [0.0, 30.0, -30.0].map(|y| grunt(&mut app, POOL + Vec2::new(0.0, y)));
        cast(&mut app, &[Spell::Lightning], Vec2::ZERO);
        run_frames(&mut app, 15);
        assert_eq!(bodies.map(|it| lost(&app, it)), [DAMAGE, 0.0, 0.0]);
        assert_eq!(app.world().resource::<Shocks>().0, 0);
    }

    #[test]
    fn a_shot_that_bounces_about_in_a_puddle_shocks_it_once() {
        let mut app = fight();
        lay(&mut app, Matter::Water, POOL, Vec2::new(120.0, 50.0));
        let aside = grunt(&mut app, POOL + 35.0 * Vec2::Y);
        for x in [-80.0, 80.0] {
            grunt(&mut app, POOL + x * Vec2::X);
        }
        cast(&mut app, &[Spell::Bounce, Spell::Lightning], POOL);
        run_frames(&mut app, 15);
        assert_eq!(app.world().resource::<Shocks>().0, 1);
        assert_eq!(lost(&app, aside), DAMAGE);
    }

    #[test]
    fn thrown_together_with_a_flask_it_shocks_the_puddle_once_the_water_has_landed() {
        let mut app = fight();
        let crowd = [-26.0, 0.0, 26.0].map(|y| grunt(&mut app, POOL + Vec2::new(0.0, y)));
        cast(
            &mut app,
            &[Spell::DoubleCast, Spell::WaterFlask, Spell::Lightning],
            Vec2::new(150.0, 0.0),
        );
        run_frames(&mut app, 15);
        let hurt = crowd.iter().filter(|it| lost(&app, **it) >= DAMAGE).count();
        assert_eq!(hurt, 3);
    }

    #[test]
    fn the_damage_of_the_shot_is_what_runs_through_the_water() {
        let mut app = fight();
        lay(&mut app, Matter::Water, POOL, Vec2::splat(50.0));
        let aside = grunt(&mut app, POOL + 30.0 * Vec2::Y);
        cast(&mut app, &[Spell::DamageUp, Spell::Lightning], Vec2::ZERO);
        run_frames(&mut app, 15);
        assert_eq!(lost(&app, aside), 2.0 * DAMAGE);
    }

    fn player(app: &mut App) -> Entity {
        let mut players = app.world_mut().query_filtered::<Entity, With<Player>>();
        players.single(app.world()).unwrap()
    }

    #[test]
    fn a_player_who_feels_lightning_is_shocked_once_in_the_water_it_runs_through() {
        for (feels, is_wet) in [(true, true), (true, false), (false, true)] {
            let mut app = fight();
            app.insert_resource(PlayerFeels {
                lightning: feels,
                ..default()
            });
            if is_wet {
                lay(&mut app, Matter::Water, Vec2::ZERO, Vec2::splat(60.0));
            }
            cast(&mut app, &[Spell::Lightning], Vec2::ZERO);
            run_frames(&mut app, 15);
            let player = player(&mut app);
            let expected = if feels && is_wet { DAMAGE } else { 0.0 };
            assert_eq!(lost(&app, player), expected);
        }
    }

    #[test]
    fn it_hurts_the_boss_in_water_and_never_the_player() {
        let mut app = fight();
        lay(&mut app, Matter::Water, Vec2::ZERO, Vec2::new(300.0, 60.0));
        let at = Vec2::new(200.0, 0.0);
        let boss = app.world_mut().spawn(boss(STILL, 500.0, at)).id();
        cast(&mut app, &[Spell::Lightning], Vec2::ZERO);
        run_frames(&mut app, 5);
        assert!(lost(&app, boss) >= 2.0 * DAMAGE);
        let player = player(&mut app);
        assert_eq!(lost(&app, player), 0.0);
    }
}
