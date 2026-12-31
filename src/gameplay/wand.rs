//! Wands: they aim at the enemy nearest to the player and cast the spells in their
//! slots on their own.

use std::time::Duration;

use bevy::prelude::*;

use super::{
    Step,
    enemy::Enemy,
    player::Player,
    projectile::release,
    spell::{Cast, Spell, next_cast},
};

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
    slots: Vec<Option<Spell>>,
    cast_delay: Duration,
    recharge: Duration,
    max_mana: f32,
    mana_per_second: f32,
    mana: f32,
    next_slot: usize,
    pause: Duration,
}

impl Wand {
    fn starting() -> Self {
        Self {
            slots: vec![
                Some(Spell::DoubleCast),
                Some(Spell::Spark),
                Some(Spell::Spark),
                None,
            ],
            cast_delay: Duration::from_millis(200),
            recharge: Duration::from_millis(800),
            max_mana: 50.0,
            mana_per_second: 20.0,
            mana: 50.0,
            next_slot: 0,
            pause: Duration::ZERO,
        }
    }

    fn with_every_spell() -> Self {
        Self {
            slots: vec![
                Some(Spell::DoubleCast),
                Some(Spell::Spark),
                Some(Spell::Spark),
                None,
                Some(Spell::TriggerSpark),
                Some(Spell::Bomb),
                Some(Spell::DamageUp),
                Some(Spell::Bounce),
                Some(Spell::Spark),
            ],
            mana_per_second: 35.0,
            ..Self::starting()
        }
    }

    /// The slots in casting order.
    pub fn slots(&self) -> &[Option<Spell>] {
        &self.slots
    }

    /// Exchanges the contents of two slots. The wand's next cast starts over from the
    /// first slot. Panics if either slot does not exist.
    pub fn swap_slots(&mut self, a: usize, b: usize) {
        self.slots.swap(a, b);
        self.next_slot = 0;
    }

    fn pass_time(&mut self, delta: Duration) {
        self.pause = self.pause.saturating_sub(delta);
        self.mana = (self.mana + self.mana_per_second * delta.as_secs_f32()).min(self.max_mana);
    }

    fn try_cast(&mut self) -> Option<Cast> {
        if !self.pause.is_zero() {
            return None;
        }
        let cast = next_cast(&self.slots, self.next_slot)?;
        if self.mana < cast.mana_cost.min(self.max_mana) {
            return None;
        }
        self.mana = (self.mana - cast.mana_cost).max(0.0);
        self.pause = match cast.next {
            Some(_) => self.cast_delay,
            None => self.recharge,
        };
        self.next_slot = cast.next.unwrap_or(0);
        Some(cast)
    }
}

fn equip_player(player: On<Add<Player>>, mut commands: Commands) {
    commands.spawn((Wand::with_every_spell(), ChildOf(player.entity)));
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
        wand.pass_time(time.delta());
        let Some(target) = target else {
            continue;
        };
        let Some(cast) = wand.try_cast() else {
            continue;
        };
        let direction = (target - from).normalize_or(Vec2::X);
        release(cast.shots, from, direction, &mut commands);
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
        combat::{CombatPlugin, Health},
        enemy::enemy,
        player::PlayerPlugin,
        projectile::{Projectile, ProjectilePlugin},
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

    fn wand(slots: &[Option<Spell>], mana: f32, max_mana: f32) -> Wand {
        Wand {
            slots: slots.to_vec(),
            cast_delay: Duration::from_millis(100),
            recharge: Duration::from_millis(300),
            max_mana,
            mana_per_second: 10.0,
            mana,
            next_slot: 0,
            pause: Duration::ZERO,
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
    fn swapping_slots_changes_the_casts_and_starts_over_from_the_left() {
        let slots = [
            Some(Spell::Spark),
            Some(Spell::DoubleCast),
            Some(Spell::Spark),
        ];
        let mut wand = wand(&slots, 90.0, 90.0);
        assert_eq!(wand.try_cast().unwrap().shots.len(), 1);
        wand.swap_slots(0, 1);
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
        hold(&mut app, Wand::starting());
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
    fn a_pair_flies_side_by_side_at_the_enemy() {
        let mut app = playing((PlayerPlugin, WandPlugin));
        hold(&mut app, Wand::starting());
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
        hold(&mut app, Wand::starting());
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
    fn every_spell_can_be_found_in_the_wand_a_run_starts_with() {
        let wand = Wand::with_every_spell();
        for spell in [
            Spell::Spark,
            Spell::Bomb,
            Spell::DoubleCast,
            Spell::DamageUp,
            Spell::Bounce,
            Spell::TriggerSpark,
        ] {
            assert!(wand.slots().contains(&Some(spell)), "{spell:?}");
        }
    }
}
