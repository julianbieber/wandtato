//! Wands: they aim at the nearest enemy no wall protects and cast the spells in their
//! slots on their own.

use std::time::Duration;

use bevy::prelude::*;

use super::{
    Step,
    arena::Level,
    enemy::Enemy,
    player::Player,
    projectile::release,
    spell::{Cast, Spell, next_cast},
};

/// The most wands the player may hold.
pub const MOST_WANDS: usize = 3;

const ROOM_FOR_A_SHOT: f32 = 4.0;

pub struct WandPlugin;

impl Plugin for WandPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(equip_player)
            .add_systems(Update, fire.in_set(Step::Fire));
    }
}

/// What tells one wand from another apart from the spells in it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Design {
    pub name: &'static str,
    slots: usize,
    cast_delay: Duration,
    recharge: Duration,
    max_mana: f32,
    mana_per_second: f32,
}

impl Design {
    const STARTING: Self = Self {
        name: "Starting wand",
        slots: 4,
        cast_delay: Duration::from_millis(200),
        recharge: Duration::from_millis(800),
        max_mana: 50.0,
        mana_per_second: 20.0,
    };

    pub const QUICK: Self = Self {
        name: "Quick wand",
        slots: 3,
        cast_delay: Duration::from_millis(100),
        recharge: Duration::from_millis(400),
        max_mana: 30.0,
        mana_per_second: 20.0,
    };

    pub const DEEP: Self = Self {
        name: "Deep wand",
        slots: 7,
        cast_delay: Duration::from_millis(300),
        recharge: Duration::from_millis(1200),
        max_mana: 120.0,
        mana_per_second: 40.0,
    };

    /// Everything but the name, one figure to a line, for the player.
    pub fn figures(&self) -> String {
        format!(
            "{} slots\nCast delay {:.1} s\nRecharge {:.1} s\nMana {:.0}, +{:.0}/s",
            self.slots,
            self.cast_delay.as_secs_f32(),
            self.recharge.as_secs_f32(),
            self.max_mana,
            self.mana_per_second,
        )
    }
}

/// A wand, held by being a child of the player.
#[derive(Component)]
pub struct Wand {
    design: Design,
    slots: Vec<Option<Spell>>,
    mana: f32,
    next_slot: usize,
    pause: Duration,
}

impl Wand {
    /// A wand without spells, with full mana and ready to cast.
    pub fn empty(design: Design) -> Self {
        Self {
            design,
            slots: vec![None; design.slots],
            mana: design.max_mana,
            next_slot: 0,
            pause: Duration::ZERO,
        }
    }

    fn starting() -> Self {
        let mut wand = Self::empty(Design::STARTING);
        wand.put(0, Some(Spell::DoubleCast));
        wand.put(1, Some(Spell::Spark));
        wand.put(2, Some(Spell::Spark));
        wand
    }

    pub fn design(&self) -> &Design {
        &self.design
    }

    /// The slots in casting order.
    pub fn slots(&self) -> &[Option<Spell>] {
        &self.slots
    }

    /// Puts `spell` in a slot, or empties it, and returns what was there. The wand's
    /// next cast starts over from the first slot. Panics if there is no such slot.
    pub fn put(&mut self, slot: usize, spell: Option<Spell>) -> Option<Spell> {
        self.next_slot = 0;
        std::mem::replace(&mut self.slots[slot], spell)
    }

    /// The slot of the spell the next cast starts with, or `None` if the wand holds
    /// no spell.
    pub fn next_spell(&self) -> Option<usize> {
        (self.next_slot..self.slots.len()).find(|slot| self.slots[*slot].is_some())
    }

    /// How full the mana pool is, from 0 to 1.
    pub fn mana_share(&self) -> f32 {
        self.mana / self.design.max_mana
    }

    /// How full the mana pool has to be for the next cast, from 0 to 1. Zero if the
    /// wand holds no spell.
    pub fn needed_mana_share(&self) -> f32 {
        next_cast(&self.slots, self.next_slot)
            .map_or(0.0, |cast| self.needed_mana(&cast) / self.design.max_mana)
    }

    /// How much of the recharge after the last spell has passed, from 0 to 1. Stays at
    /// 1 during the cast delay between two spells.
    pub fn recharge_share(&self) -> f32 {
        if self.next_slot > 0 {
            return 1.0;
        }
        1.0 - self.pause.div_duration_f32(self.design.recharge)
    }

    fn needed_mana(&self, cast: &Cast) -> f32 {
        cast.mana_cost.min(self.design.max_mana)
    }

    fn pass_time(&mut self, delta: Duration) {
        self.pause = self.pause.saturating_sub(delta);
        let refilled = self.mana + self.design.mana_per_second * delta.as_secs_f32();
        self.mana = refilled.min(self.design.max_mana);
    }

    fn try_cast(&mut self) -> Option<Cast> {
        if !self.pause.is_zero() {
            return None;
        }
        let cast = next_cast(&self.slots, self.next_slot)?;
        if self.mana < self.needed_mana(&cast) {
            return None;
        }
        self.mana = (self.mana - cast.mana_cost).max(0.0);
        self.pause = match cast.next {
            Some(_) => self.design.cast_delay,
            None => self.design.recharge,
        };
        self.next_slot = cast.next.unwrap_or(0);
        Some(cast)
    }
}

fn equip_player(player: On<Add<Player>>, mut commands: Commands) {
    commands.spawn((Wand::starting(), ChildOf(player.entity)));
}

fn fire(
    time: Res<Time>,
    level: Res<Level>,
    player: Single<&Transform, With<Player>>,
    enemies: Query<&Transform, With<Enemy>>,
    mut wands: Query<&mut Wand>,
    mut commands: Commands,
) {
    let from = player.translation.truncate();
    let target = nearest(
        &level,
        from,
        enemies.iter().map(|at| at.translation.truncate()),
    );
    for mut wand in &mut wands {
        wand.pass_time(time.delta());
        let Some(target) = target else {
            continue;
        };
        let Some(cast) = wand.try_cast() else {
            continue;
        };
        let direction = (target - from).normalize_or(Vec2::X);
        release(cast.shots, from, direction, &level, &mut commands);
    }
}

fn nearest(level: &Level, from: Vec2, targets: impl Iterator<Item = Vec2>) -> Option<Vec2> {
    let mut targets: Vec<Vec2> = targets.collect();
    targets.sort_by(|a, b| {
        from.distance_squared(*a)
            .total_cmp(&from.distance_squared(*b))
    });
    targets
        .into_iter()
        .find(|target| level.has_free_line(from, *target, ROOM_FOR_A_SHOT))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        gameplay::{
            combat::{CombatPlugin, Health},
            enemy::enemy,
            player::PlayerPlugin,
            projectile::{Projectile, ProjectilePlugin},
            testing::{count, playing, run_frames},
        },
        screens::Screen,
    };

    const STILL: Enemy = Enemy {
        speed: 0.0,
        damage: 0.0,
    };

    #[test]
    fn the_nearest_target_is_picked() {
        let targets = [Vec2::new(9.0, 0.0), Vec2::new(0.0, -3.0), Vec2::splat(5.0)];
        assert_eq!(
            nearest(&Level::default(), Vec2::ZERO, targets.into_iter()),
            Some(targets[1])
        );
        assert_eq!(
            nearest(&Level::default(), Vec2::ZERO, std::iter::empty()),
            None
        );
    }

    fn wand(slots: &[Option<Spell>], mana: f32, max_mana: f32) -> Wand {
        let design = Design {
            name: "Test wand",
            slots: slots.len(),
            cast_delay: Duration::from_millis(100),
            recharge: Duration::from_millis(300),
            max_mana,
            mana_per_second: 10.0,
        };
        Wand {
            slots: slots.to_vec(),
            mana,
            ..Wand::empty(design)
        }
    }

    fn hold(app: &mut App, wand: Wand) {
        *app.world_mut()
            .query::<&mut Wand>()
            .single_mut(app.world_mut())
            .unwrap() = wand;
    }

    fn cast_times(wand: &mut Wand, ticks: usize) -> Vec<usize> {
        (0..ticks)
            .filter(|tick| {
                if *tick > 0 {
                    wand.pass_time(Duration::from_millis(100));
                }
                wand.try_cast().is_some()
            })
            .collect()
    }

    #[test]
    fn casts_are_a_cast_delay_apart_and_a_recharge_follows_the_last() {
        let mut wand = wand(&[Some(Spell::Spark), Some(Spell::Spark), None], 90.0, 90.0);
        assert_eq!(cast_times(&mut wand, 10), [0, 1, 4, 5, 8, 9]);
    }

    #[test]
    fn changing_a_slot_changes_the_casts_and_starts_over_from_the_left() {
        let slots = [
            Some(Spell::Spark),
            Some(Spell::DoubleCast),
            Some(Spell::Spark),
        ];
        let mut wand = wand(&slots, 90.0, 90.0);
        assert_eq!(wand.try_cast().unwrap().shots.len(), 1);
        assert_eq!(wand.put(0, Some(Spell::DoubleCast)), Some(Spell::Spark));
        wand.put(1, Some(Spell::Spark));
        wand.pass_time(Duration::from_secs(1));
        assert_eq!(wand.try_cast().unwrap().shots.len(), 2);
    }

    #[test]
    fn a_wand_short_of_mana_waits_until_it_can_pay_for_the_whole_cast() {
        let slots = [
            Some(Spell::DoubleCast),
            Some(Spell::Spark),
            Some(Spell::Spark),
        ];
        let mut wand = wand(&slots, 0.0, 50.0);
        wand.pass_time(Duration::from_secs(1));
        assert_eq!(wand.try_cast(), None);
        assert_eq!(wand.mana, 10.0);
        wand.pass_time(Duration::from_millis(500));
        assert_eq!(wand.try_cast().unwrap().shots.len(), 2);
        assert_eq!(wand.mana, 3.0);
    }

    #[test]
    fn mana_and_the_mana_needed_are_shares_of_the_pool() {
        let mut wand = wand(&[Some(Spell::Bomb), Some(Spell::Spark)], 20.0, 40.0);
        assert_eq!((wand.mana_share(), wand.needed_mana_share()), (0.5, 0.25));
        wand.try_cast();
        assert_eq!((wand.mana_share(), wand.needed_mana_share()), (0.25, 0.125));
    }

    #[test]
    fn no_more_mana_is_needed_than_the_pool_holds() {
        assert_eq!(
            wand(&[Some(Spell::Bomb)], 0.0, 4.0).needed_mana_share(),
            1.0
        );
        assert_eq!(wand(&[None], 0.0, 4.0).needed_mana_share(), 0.0);
    }

    #[test]
    fn the_recharge_runs_after_the_last_spell_only() {
        let mut wand = wand(&[Some(Spell::Spark), Some(Spell::Spark)], 90.0, 90.0);
        assert_eq!(wand.recharge_share(), 1.0);
        wand.try_cast();
        assert_eq!(wand.recharge_share(), 1.0);
        wand.pass_time(Duration::from_millis(100));
        wand.try_cast();
        assert_eq!(wand.recharge_share(), 0.0);
        wand.pass_time(Duration::from_millis(150));
        assert_eq!(wand.recharge_share(), 0.5);
        wand.pass_time(Duration::from_millis(150));
        assert_eq!(wand.recharge_share(), 1.0);
    }

    #[test]
    fn the_next_spell_is_the_first_one_not_yet_cast() {
        let mut wand = wand(&[None, Some(Spell::Spark), Some(Spell::Bomb)], 90.0, 90.0);
        assert_eq!(wand.next_spell(), Some(1));
        wand.try_cast();
        assert_eq!(wand.next_spell(), Some(2));
        wand.pass_time(Duration::from_millis(100));
        wand.try_cast();
        assert_eq!(wand.next_spell(), Some(1));
        assert_eq!(Wand::empty(Design::QUICK).next_spell(), None);
    }

    #[test]
    fn a_cast_dearer_than_the_whole_pool_goes_off_at_full_mana() {
        let mut wand = wand(&[Some(Spell::Spark)], 0.0, 4.0);
        wand.pass_time(Duration::from_millis(300));
        assert_eq!(wand.try_cast(), None);
        wand.pass_time(Duration::from_secs(1));
        assert!(wand.try_cast().is_some());
        assert_eq!(wand.mana, 0.0);
    }

    #[test]
    fn mana_refills_no_further_than_its_maximum() {
        let mut wand = wand(&[], 0.0, 5.0);
        wand.pass_time(Duration::from_secs(60));
        assert_eq!(wand.mana, 5.0);
    }

    #[test]
    fn the_starting_wand_is_never_held_up_by_mana() {
        let mut wand = Wand::starting();
        let times = cast_times(&mut wand, 801);
        assert_eq!(times, (0..=800).step_by(8).collect::<Vec<_>>());
    }

    #[test]
    fn the_player_waits_for_an_enemy_and_then_fires_pairs_with_pauses() {
        let mut app = playing((PlayerPlugin, WandPlugin));
        run_frames(&mut app, 5);
        assert_eq!(count::<Projectile>(&mut app), 0);
        app.world_mut()
            .spawn(enemy(STILL, 10.0, Vec2::new(0.0, 200.0)));
        run_frames(&mut app, 1);
        assert_eq!(count::<Projectile>(&mut app), 2);
        run_frames(&mut app, 7);
        assert_eq!(count::<Projectile>(&mut app), 2);
        run_frames(&mut app, 1);
        assert_eq!(count::<Projectile>(&mut app), 4);
    }

    #[test]
    fn two_wands_fire_at_their_own_pace_from_their_own_mana() {
        let mut app = playing((PlayerPlugin, WandPlugin));
        hold(&mut app, wand(&[Some(Spell::Spark)], 5.0, 5.0));
        let player = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        let mut quick = Wand::empty(Design::QUICK);
        quick.put(0, Some(Spell::Spark));
        app.world_mut().spawn((quick, ChildOf(player)));
        app.world_mut()
            .spawn(enemy(STILL, 10.0, Vec2::new(0.0, 200.0)));
        let shots: Vec<usize> = (0..9)
            .map(|_| {
                run_frames(&mut app, 1);
                count::<Projectile>(&mut app)
            })
            .collect();
        assert_eq!(shots, [2, 2, 2, 2, 3, 4, 4, 4, 5]);
    }

    #[test]
    fn a_new_run_starts_with_the_starting_wand_only() {
        let mut app = playing((PlayerPlugin, WandPlugin));
        let player = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        app.world_mut()
            .spawn((Wand::empty(Design::DEEP), ChildOf(player)));
        app.world_mut()
            .resource_mut::<NextState<Screen>>()
            .set(Screen::Gameplay);
        run_frames(&mut app, 1);
        let held: Vec<Design> = app
            .world_mut()
            .query::<&Wand>()
            .iter(app.world())
            .map(|wand| *wand.design())
            .collect();
        assert_eq!(held, [Design::STARTING]);
    }

    #[test]
    fn a_pair_flies_side_by_side_at_the_enemy() {
        let mut app = playing((PlayerPlugin, WandPlugin));
        app.world_mut()
            .spawn(enemy(STILL, 10.0, Vec2::new(0.0, -200.0)));
        run_frames(&mut app, 1);
        let mut shots: Vec<(f32, Vec2)> = app
            .world_mut()
            .query::<(&Transform, &Projectile)>()
            .iter(app.world())
            .map(|(at, shot)| (at.translation.x, shot.velocity))
            .collect();
        shots.sort_by(|a, b| a.0.total_cmp(&b.0));
        let velocity = Vec2::new(0.0, -600.0);
        assert_eq!(shots, [(-7.0, velocity), (7.0, velocity)]);
    }

    #[test]
    fn both_shots_of_a_pair_hit_a_distant_enemy() {
        let mut app = playing((CombatPlugin, PlayerPlugin, ProjectilePlugin, WandPlugin));
        let target = app
            .world_mut()
            .spawn(enemy(STILL, 100.0, Vec2::new(480.0, 0.0)))
            .id();
        run_frames(&mut app, 10);
        assert_eq!(app.world().get::<Health>(target).unwrap().current, 80.0);
    }

    #[test]
    fn a_trigger_spark_followed_by_a_bomb_explodes_where_the_spark_hits() {
        let mut app = playing((CombatPlugin, PlayerPlugin, ProjectilePlugin, WandPlugin));
        let slots = [Some(Spell::TriggerSpark), Some(Spell::Bomb)];
        hold(&mut app, wand(&slots, 90.0, 90.0));
        let mut spawn = |x| {
            let at = Vec2::new(x, 0.0);
            app.world_mut().spawn(enemy(STILL, 100.0, at)).id()
        };
        let [struck, beside, beyond] = [180.0, 230.0, 330.0].map(&mut spawn);
        run_frames(&mut app, 4);
        let health = |entity| app.world().get::<Health>(entity).unwrap().current;
        assert_eq!(health(struck), 65.0);
        assert_eq!(health(beside), 75.0);
        assert_eq!(health(beyond), 100.0);
    }

    #[test]
    fn a_target_behind_a_wall_is_left_for_one_that_can_be_hit() {
        let level = Level::with_a_wall_from_100_to_160_open_around_y_250();
        let behind = Vec2::new(200.0, 0.0);
        let free = Vec2::new(-400.0, 0.0);
        assert_eq!(
            nearest(&level, Vec2::ZERO, [behind, free].into_iter()),
            Some(free)
        );
        assert_eq!(nearest(&level, Vec2::ZERO, [behind].into_iter()), None);
    }
}
