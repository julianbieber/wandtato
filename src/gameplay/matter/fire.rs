//! What burns, how fire gets from one grain to the next, and what it does to bodies that
//! stand in it.

use std::time::Duration;

use bevy::prelude::*;

use super::{
    Glowing, Grains, Matter,
    lying::{cell_at, cells_within, centre_of},
};
use crate::gameplay::{
    Step,
    combat::{Health, Hit, Radius},
};

const TRIES_PER_SECOND: f32 = 14.0;
const CATCHES_WITHIN: f32 = 7.0;
const CAUGHT_IN_A_BLAST: f32 = 0.35;
const UNEVEN: f32 = 0.25;

const BURN_PAUSE: Duration = Duration::from_millis(400);
const BURN_DAMAGE: f32 = 6.0;
const HOT_BURN_DAMAGE: f32 = 10.0;
const HOT: f32 = 1.0;
const LEAST_FLAMES: usize = 4;

pub fn burn(app: &mut App) {
    app.add_systems(Update, hurt.in_set(Step::Collide));
}

#[derive(Component)]
struct BurnPause(Timer);

fn hurt(
    time: Res<Time>,
    grains: Res<Grains>,
    mut bodies: Query<(Entity, &Transform, &Radius, Option<&mut BurnPause>), With<Health>>,
    mut commands: Commands,
) {
    let is_any_burning = grains.is_any_burning();
    for (entity, at, radius, burnt) in &mut bodies {
        if let Some(mut burnt) = burnt
            && !burnt.0.tick(time.delta()).is_finished()
        {
            continue;
        }
        let at = at.translation.truncate();
        if is_any_burning && grains.flames_within(at, radius.0) {
            let damage = if grains.hottest_within(at, radius.0) > HOT {
                HOT_BURN_DAMAGE
            } else {
                BURN_DAMAGE
            };
            commands
                .entity(entity)
                .try_insert(BurnPause(Timer::new(BURN_PAUSE, TimerMode::Once)));
            commands.trigger(Hit { entity, damage });
        }
    }
}

impl Grains {
    /// Where grains burn in the open, and how hot each still is: up to one, but for oil,
    /// which starts hotter.
    pub fn burning(&self) -> impl Iterator<Item = (Vec2, f32)> {
        self.glowing
            .iter()
            .filter(|it| it.matter == Matter::Fire && self.lying.column(it.cell).is_aflame())
            .map(|it| (centre_of(it.cell), it.heat))
    }

    fn is_any_burning(&self) -> bool {
        self.glowing.iter().any(|it| it.matter == Matter::Fire)
    }

    fn flames_within(&self, at: Vec2, reach: f32) -> bool {
        let flames = cells_within(at, reach)
            .filter(|(cell, _)| self.lying.column(*cell).is_aflame())
            .take(LEAST_FLAMES);
        flames.count() == LEAST_FLAMES
    }

    fn hottest_within(&self, at: Vec2, reach: f32) -> f32 {
        self.burning()
            .filter(|(flame, _)| flame.distance_squared(at) <= reach * reach)
            .map(|(_, heat)| heat)
            .fold(0.0, f32::max)
    }

    pub(super) fn spread_fire(&mut self, seconds: f32) {
        let chance = 1.0 - (-TRIES_PER_SECOND * seconds).exp();
        let mut boiling = Vec::new();
        for index in 0..self.glowing.len() {
            if self.dice.between(0.0, 1.0) > chance {
                continue;
            }
            let cell = self.glowing[index].cell;
            if self.lying.column(cell).is_hot() {
                let near = cell_at(centre_of(cell) + self.dice.in_circle() * CATCHES_WITHIN);
                if self.lying.column(near).is_wet_or_icy() {
                    boiling.push(near);
                } else {
                    self.ignite(near);
                }
            }
        }
        self.boil_around(&boiling);
    }

    fn ignite(&mut self, cell: IVec2) {
        if let Some(heat) = self.lying.ignite(cell) {
            self.glowing.push(Glowing {
                cell,
                matter: Matter::Fire,
                heat: heat * self.dice.between(1.0 - UNEVEN, 1.0),
            });
        }
    }

    pub(super) fn catch_in_a_blast(&mut self, first: usize) {
        for flying in &mut self.flying[first..] {
            if let Some(heat) = flying.grain.matter.traits().fuel
                && self.dice.between(0.0, 1.0) < CAUGHT_IN_A_BLAST
            {
                flying.grain.matter = Matter::Fire;
                flying.heat = heat;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        arena::Level,
        bolt::{Bolt, BoltPlugin, bolt},
        boss::{BossPlugin, boss},
        combat::CombatPlugin,
        enemy::{Enemy, EnemyPlugin, Kind, enemy_of_kind},
        matter::{Grain, MatterPlugin},
        player::{Player, PlayerPlugin},
        projectile::{ProjectilePlugin, release},
        spell::{Spell, next_cast},
        testing::{FRAME, playing, run_frames},
    };

    const AT: Vec2 = Vec2::new(300.0, 0.0);
    const STILL: Enemy = Enemy {
        speed: 0.0,
        damage: 0.0,
    };

    fn fight() -> App {
        playing((
            CombatPlugin,
            PlayerPlugin,
            EnemyPlugin,
            BossPlugin,
            ProjectilePlugin,
            BoltPlugin,
            MatterPlugin,
        ))
    }

    fn grains(app: &App) -> &Grains {
        app.world().resource::<Grains>()
    }

    fn lay(grains: &mut Grains, matter: Matter, from: Vec2, to: Vec2) {
        let (from, to) = (cell_at(from), cell_at(to));
        for y in from.y..to.y {
            for x in from.x..to.x {
                let cell = IVec2::new(x, y);
                grains.lying.grow(Grain { matter, shade: 0 }, cell);
                if let Some(heat) = matter.glows_for().map(|_| 1.0) {
                    grains.glowing.push(Glowing { cell, matter, heat });
                }
            }
        }
    }

    fn lay_around(app: &mut App, matter: Matter, at: Vec2, reach: f32) {
        let mut grains = app.world_mut().resource_mut::<Grains>();
        lay(&mut grains, matter, at - reach, at + reach);
    }

    fn amount(grains: &Grains, matter: Matter) -> usize {
        let columns = grains.lying.cells().map(|cell| grains.lying.column(cell));
        columns
            .filter(|column| column.top().is_some_and(|it| it.matter == matter))
            .count()
    }

    fn lost(app: &App, entity: Entity) -> f32 {
        let health = app.world().get::<Health>(entity).unwrap();
        health.max - health.current
    }

    fn player(app: &mut App) -> Entity {
        app.world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap()
    }

    fn put(app: &mut App, entity: Entity, at: Vec2) {
        let mut place = app.world_mut().get_mut::<Transform>(entity).unwrap();
        place.translation = at.extend(0.0);
    }

    fn throw_bomb(app: &mut App, from: Vec2, direction: Vec2) {
        let cast = next_cast(&[Some(Spell::Bomb)], 0).unwrap();
        release(
            cast.shots,
            from,
            direction,
            &Level::default(),
            &mut app.world_mut().commands(),
        );
    }

    #[test]
    fn a_bomb_at_a_spitters_remains_starts_a_fire_that_burns_a_grunt_and_goes_out() {
        let mut app = fight();
        let player = player(&mut app);
        put(&mut app, player, AT - 250.0 * Vec2::X);
        for step in 0..5 {
            let at = AT + 35.0 * step as f32 * Vec2::X;
            let spitter = app
                .world_mut()
                .spawn(enemy_of_kind(Kind::Spitter, STILL, 1.0, at))
                .id();
            app.world_mut().trigger(Hit {
                entity: spitter,
                damage: 10.0,
            });
        }
        run_frames(&mut app, 20);
        let slime = amount(grains(&app), Matter::Slime);
        assert!(slime > 500, "{slime}");
        assert!(!grains(&app).is_any_burning());

        let target = app
            .world_mut()
            .spawn(enemy_of_kind(Kind::Grunt, STILL, 1.0, AT))
            .id();
        let walker = Enemy {
            speed: 90.0,
            damage: 0.0,
        };
        let follower = app
            .world_mut()
            .spawn(enemy_of_kind(
                Kind::Grunt,
                walker,
                100.0,
                AT + 250.0 * Vec2::X,
            ))
            .id();
        throw_bomb(&mut app, AT - 40.0 * Vec2::X, Vec2::X);
        let mut farthest: f32 = 0.0;
        for _ in 0..40 {
            run_frames(&mut app, 1);
            let reached = grains(&app).burning().map(|(at, _)| at.x - AT.x);
            farthest = reached.fold(farthest, f32::max);
        }
        assert!(app.world().get_entity(target).is_err());
        assert!(farthest > 140.0, "{farthest}");
        assert!(lost(&app, follower) >= BURN_DAMAGE);

        run_frames(&mut app, 200);
        assert!(!grains(&app).is_any_burning());
        assert!(amount(grains(&app), Matter::Slime) * 4 < slime);
    }

    #[test]
    fn fire_hurts_every_body_in_it_at_a_steady_pace() {
        let mut app = fight();
        let player = player(&mut app);
        put(&mut app, player, Vec2::ZERO);
        let mut bodies = vec![(player, Vec2::ZERO)];
        for (kind, at) in [
            (Kind::Grunt, AT),
            (Kind::Brute, -AT),
            (Kind::Spitter, AT.perp()),
        ] {
            let enemy = enemy_of_kind(kind, STILL, 100.0, at);
            bodies.push((app.world_mut().spawn(enemy).id(), at));
        }
        let away = Vec2::new(-700.0, 0.0);
        bodies.push((app.world_mut().spawn(boss(STILL, 100.0, away)).id(), away));
        for (_, at) in &bodies {
            lay_around(&mut app, Matter::Fire, *at, 60.0);
        }
        let seconds = 2.0;
        run_frames(&mut app, (seconds / FRAME) as usize);
        let hits = (seconds / BURN_PAUSE.as_secs_f32()).round();
        for (body, _) in bodies {
            let lost = lost(&app, body) / BURN_DAMAGE;
            assert!((lost - hits).abs() <= 1.0, "{lost} of {hits}");
        }
    }

    #[test]
    fn a_body_beside_a_fire_or_on_a_single_ember_is_not_hurt() {
        for (matter, at, reach) in [
            (Matter::Fire, Vec2::new(60.0, 0.0), 20.0),
            (Matter::Fire, Vec2::ZERO, 1.0),
            (Matter::Ember, Vec2::ZERO, 20.0),
        ] {
            let mut app = fight();
            let player = player(&mut app);
            put(&mut app, player, Vec2::ZERO);
            lay_around(&mut app, matter, at, reach);
            run_frames(&mut app, 10);
            assert_eq!(lost(&app, player), 0.0, "{matter:?} {at}");
        }
    }

    fn after_burning(fuel: Matter, seconds: f32) -> (usize, Grains) {
        let mut grains = Grains::default();
        lay(
            &mut grains,
            fuel,
            Vec2::new(0.0, -20.0),
            Vec2::new(200.0, 20.0),
        );
        lay(
            &mut grains,
            Matter::Ember,
            Vec2::new(-6.0, -20.0),
            Vec2::new(0.0, 20.0),
        );
        let count = grains.lying.count();
        for _ in 0..(seconds * 60.0) as usize {
            grains.pass(1.0 / 60.0, &Level::default());
        }
        (count, grains)
    }

    #[test]
    fn embers_set_all_fuel_alight_and_the_fire_leaves_only_ash() {
        for fuel in [Matter::Slime, Matter::Grass, Matter::Oil] {
            let (_, grains) = after_burning(fuel, 1.5);
            assert!(grains.is_any_burning());
            assert!(amount(&grains, fuel) > 0);
            let (count, grains) = after_burning(fuel, 20.0);
            assert!(!grains.is_any_burning());
            assert!(amount(&grains, fuel) * 50 < count, "{fuel:?}");
            assert_eq!(grains.lying.count(), count);
            assert_eq!(
                grains.lying.removable(),
                count - amount(&grains, Matter::Grass)
            );
        }
    }

    #[test]
    fn oil_burns_longer_than_slime_and_hurts_more_at_first() {
        let burning_after = |fuel, seconds: f32| {
            let mut grains = Grains::default();
            lay(&mut grains, fuel, Vec2::ZERO, Vec2::splat(20.0));
            for (cell, _) in cells_within(Vec2::splat(10.0), 20.0) {
                grains.ignite(cell);
            }
            for _ in 0..(seconds * 60.0) as usize {
                grains.pass(1.0 / 60.0, &Level::default());
            }
            grains.burning().count()
        };
        assert_eq!(burning_after(Matter::Slime, 3.1), 0);
        assert_eq!(burning_after(Matter::Oil, 4.4), 100);

        let first_burn = |heat| {
            let mut app = fight();
            let player = player(&mut app);
            put(&mut app, player, Vec2::ZERO);
            lay_around(&mut app, Matter::Fire, Vec2::ZERO, 30.0);
            let mut grains = app.world_mut().resource_mut::<Grains>();
            grains.glowing.iter_mut().for_each(|it| it.heat = heat);
            run_frames(&mut app, 1);
            lost(&app, player)
        };
        assert_eq!(first_burn(1.0), BURN_DAMAGE);
        assert_eq!(first_burn(2.0), HOT_BURN_DAMAGE);
    }

    #[test]
    fn nothing_else_burns_and_nothing_burns_by_itself() {
        for matter in [Matter::Blood, Matter::Earth, Matter::Chip, Matter::Ash] {
            let (_, grains) = after_burning(matter, 2.0);
            assert!(!grains.is_any_burning(), "{matter:?}");
        }
        let mut grains = Grains::default();
        lay(&mut grains, Matter::Slime, Vec2::ZERO, Vec2::splat(40.0));
        lay(&mut grains, Matter::Grass, -Vec2::splat(40.0), Vec2::ZERO);
        lay(&mut grains, Matter::Oil, Vec2::ZERO, Vec2::new(40.0, -40.0));
        for _ in 0..600 {
            grains.pass(1.0 / 60.0, &Level::default());
        }
        assert!(!grains.is_any_burning());
    }

    #[test]
    fn earth_smothers_a_fire_and_blood_does_not() {
        for (matter, is_burning) in [(Matter::Earth, false), (Matter::Blood, true)] {
            let mut grains = Grains::default();
            lay(&mut grains, Matter::Fire, Vec2::ZERO, Vec2::splat(20.0));
            lay(&mut grains, matter, Vec2::ZERO, Vec2::splat(20.0));
            assert_eq!(grains.burning().count() > 0, is_burning, "{matter:?}");
        }
    }

    #[test]
    fn a_bolt_that_ends_leaves_slime() {
        let mut app = fight();
        let player = player(&mut app);
        put(&mut app, player, Vec2::ZERO);
        app.world_mut()
            .spawn(bolt(1.0, Vec2::new(-60.0, 0.0), Vec2::ZERO));
        run_frames(&mut app, 15);
        let mut bolts = app.world_mut().query::<&Bolt>();
        assert_eq!(bolts.iter(app.world()).count(), 0);
        assert!(amount(grains(&app), Matter::Slime) > 20);
    }

    #[test]
    fn a_blast_sets_grass_alight_and_the_same_seed_burns_the_same() {
        let burnt = || {
            let mut app = fight();
            lay_around(&mut app, Matter::Grass, AT, 90.0);
            let grunt = enemy_of_kind(Kind::Grunt, STILL, 1.0, AT);
            app.world_mut().spawn(grunt);
            throw_bomb(&mut app, AT - 40.0 * Vec2::X, Vec2::X);
            run_frames(&mut app, 25);
            grains(&app).burning().collect::<Vec<_>>()
        };
        let first = burnt();
        assert!(first.len() > 100, "{}", first.len());
        assert_eq!(first, burnt());
    }

    #[test]
    fn every_wave_grows_its_grass_anew_and_takes_nothing_along() {
        use crate::gameplay::Phase;
        let mut app = fight();
        app.insert_resource(Level::maze(3, 8));
        for phase in [Phase::Break, Phase::Fighting] {
            app.world_mut()
                .spawn(bolt(1.0, Vec2::new(-200.0, 0.0), Vec2::ZERO));
            app.world_mut()
                .resource_mut::<NextState<Phase>>()
                .set(phase);
            run_frames(&mut app, 1);
        }
        let grains = grains(&app);
        assert!(grains.flying.is_empty());
        let grass = amount(grains, Matter::Grass);
        assert!((5_000..30_000).contains(&grass), "{grass}");
        assert_eq!(grains.lying.count(), grass);
    }
}
