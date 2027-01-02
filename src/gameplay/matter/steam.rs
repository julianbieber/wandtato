//! How water and ice boil away to steam, whom the steam hurts and what it hides.

use std::time::Duration;

use bevy::{platform::collections::HashSet, prelude::*};

use super::{
    Grains, Matter, PlayerFeels,
    lying::{cells_within, centre_of, distance_to_way},
};
use crate::gameplay::{
    Step,
    arena::Level,
    combat::{Hit, Radius},
    enemy::Enemy,
    player::Player,
};

const BOILS_WITHIN: f32 = 5.0;
const GATHERS_WITHIN: f32 = 14.0;
const GATHERS_FOR: f32 = 0.5;
const LASTS: f32 = 5.0;
const LEAST_WATER: f32 = 8.0;
const WATER_OF_A_FULL_PUFF: f32 = 60.0;
const LEAST_REACH: f32 = 10.0;
const MOST_REACH: f32 = 26.0;

const SCALD_PAUSE: Duration = Duration::from_millis(500);
const SCALD_DAMAGE: f32 = 5.0;

pub fn scald(app: &mut App) {
    app.add_systems(Update, hurt.in_set(Step::Collide));
}

#[derive(Component)]
struct ScaldPause(Timer);

fn hurt(
    time: Res<Time>,
    grains: Res<Grains>,
    feels: Res<PlayerFeels>,
    mut enemies: Query<(Entity, &Transform, Option<&mut ScaldPause>), (With<Enemy>, With<Radius>)>,
    mut players: Query<
        (Entity, &Transform, Option<&mut ScaldPause>),
        (With<Player>, Without<Enemy>),
    >,
    mut commands: Commands,
) {
    let players = players.iter_mut().filter(|_| feels.steam);
    for (entity, at, scalded) in enemies.iter_mut().chain(players) {
        if let Some(mut scalded) = scalded
            && !scalded.0.tick(time.delta()).is_finished()
        {
            continue;
        }
        if grains.steam.covers(at.translation.truncate()) {
            commands
                .entity(entity)
                .try_insert(ScaldPause(Timer::new(SCALD_PAUSE, TimerMode::Once)));
            commands.trigger(Hit {
                entity,
                damage: SCALD_DAMAGE,
            });
        }
    }
}

/// Steam in the air, as puffs that stay where they rose.
#[derive(Default)]
pub struct Steam(Vec<Puff>);

pub struct Puff {
    pub at: Vec2,
    water: f32,
    /// In seconds.
    pub age: f32,
}

impl Puff {
    pub fn reach(&self) -> f32 {
        let share = (self.water / WATER_OF_A_FULL_PUFF).min(1.0);
        LEAST_REACH.lerp(MOST_REACH, share.sqrt())
    }

    /// How much of its time is over, from zero to one.
    pub fn faded(&self) -> f32 {
        self.age / LASTS
    }
}

impl Steam {
    /// The puffs that are thick enough to hurt and to hide what is behind them.
    pub fn thick(&self) -> impl Iterator<Item = &Puff> {
        self.0.iter().filter(|puff| puff.water >= LEAST_WATER)
    }

    fn covers(&self, at: Vec2) -> bool {
        self.thick().any(|it| it.at.distance(at) < it.reach())
    }

    fn rise(&mut self, at: Vec2, water: f32) {
        let gathering = self
            .0
            .iter_mut()
            .rev()
            .find(|it| it.age < GATHERS_FOR && it.at.distance(at) < GATHERS_WITHIN);
        match gathering {
            Some(puff) => {
                puff.water += water;
                puff.at += (at - puff.at) * water / puff.water;
            }
            None => self.0.push(Puff {
                at,
                water,
                age: 0.0,
            }),
        }
    }

    pub fn pass(&mut self, seconds: f32) {
        self.0.retain_mut(|puff| {
            puff.age += seconds;
            puff.age < LASTS
        });
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

impl Grains {
    /// Whether steam lies between two places or around one of them.
    pub fn is_hidden_by_steam(&self, from: Vec2, to: Vec2) -> bool {
        let mut puffs = self.steam.thick();
        puffs.any(|it| distance_to_way(it.at, from, to) < it.reach())
    }

    pub(super) fn boil_around(&mut self, hot: &[IVec2]) {
        let around = hot
            .iter()
            .flat_map(|cell| cells_within(centre_of(*cell), BOILS_WITHIN))
            .map(|(cell, _)| cell);
        self.boil(around);
    }

    pub(super) fn boil_in_a_blast(&mut self, level: &Level, centre: Vec2, reach: f32) {
        let Self { flying, steam, .. } = self;
        flying.retain(|it| {
            let boils = matches!(it.grain.matter, Matter::Water | Matter::Ice)
                && it.at.distance(centre) < reach
                && level.has_free_line(centre, it.at, 0.0);
            if boils {
                steam.rise(it.at, 1.0);
            }
            !boils
        });
        let mut wet = self.reached_by_a_blast(level, centre, reach);
        wet.retain(|(cell, _)| self.lying.column(*cell).is_wet_or_icy());
        self.boil(wet.into_iter().map(|(cell, _)| cell));
    }

    fn boil(&mut self, cells: impl Iterator<Item = IVec2>) {
        let mut boiled = HashSet::new();
        for cell in cells {
            if !boiled.insert(cell) {
                continue;
            }
            let water = self.lying.take_water(cell);
            if water > 0 {
                self.steam.rise(centre_of(cell), water as f32);
                self.frozen.remove(&cell);
            }
            self.lying.spoil(cell);
        }
        if !boiled.is_empty() {
            self.glowing.retain(|it| !boiled.contains(&it.cell));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        bolt::{Bolt, BoltPlugin},
        boss::{BossPlugin, boss},
        combat::{CombatPlugin, Health},
        enemy::{EnemyPlugin, Kind, enemy_of_kind},
        matter::{Glowing, Grain, MatterPlugin, lying::cell_at},
        player::PlayerPlugin,
        projectile::{Projectile, ProjectilePlugin, release},
        spell::{Spell, next_cast},
        testing::{FRAME, count, playing, run_frames},
        wand::{Wand, WandPlugin},
    };

    const STILL: Enemy = Enemy {
        speed: 0.0,
        damage: 1.0,
    };
    const POOL: Vec2 = Vec2::new(140.0, 0.0);

    fn rules(app: &mut App) {
        app.add_plugins((
            CombatPlugin,
            PlayerPlugin,
            EnemyPlugin,
            BossPlugin,
            BoltPlugin,
            ProjectilePlugin,
            MatterPlugin,
        ));
    }

    fn fight() -> App {
        playing(rules)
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

    fn spawn(app: &mut App, kind: Kind, at: Vec2) -> Entity {
        let enemy = enemy_of_kind(kind, STILL, 1000.0, at);
        app.world_mut().spawn(enemy).id()
    }

    fn cast(app: &mut App, spells: &[Spell], from: Vec2) {
        let slots: Vec<_> = spells.iter().copied().map(Some).collect();
        let shots = next_cast(&slots, 0).unwrap().shots;
        let commands = &mut app.world_mut().commands();
        release(shots, from, Vec2::X, &Level::default(), commands);
    }

    fn steam_at(app: &mut App, at: Vec2) {
        let mut grains = app.world_mut().resource_mut::<Grains>();
        grains.steam.rise(at, WATER_OF_A_FULL_PUFF);
    }

    fn grains(app: &App) -> &Grains {
        app.world().resource::<Grains>()
    }

    fn puffs(app: &App) -> usize {
        grains(app).steam.thick().count()
    }

    fn lost(app: &App, entity: Entity) -> f32 {
        let health = app.world().get::<Health>(entity).unwrap();
        health.max - health.current
    }

    fn player(app: &mut App) -> Entity {
        let mut players = app.world_mut().query_filtered::<Entity, With<Player>>();
        players.single(app.world()).unwrap()
    }

    fn wet_cells(app: &App, at: Vec2, reach: f32) -> usize {
        let cells = cells_within(at, reach);
        cells
            .filter(|(cell, _)| grains(app).lying.column(*cell).is_wet_or_icy())
            .count()
    }

    fn frames(seconds: f32) -> usize {
        (seconds / FRAME).round() as usize
    }

    #[test]
    fn a_bomb_on_a_puddle_leaves_a_cloud_that_hurts_a_grunt_silences_a_spitter_and_clears() {
        let spat_and_hurt = |is_wet: bool| {
            let mut app = fight();
            if is_wet {
                lay(&mut app, Matter::Water, POOL, Vec2::splat(45.0));
            }
            let grunt = spawn(&mut app, Kind::Grunt, POOL);
            cast(&mut app, &[Spell::Bomb], POOL - 60.0 * Vec2::X);
            run_frames(&mut app, 6);
            assert_eq!(count::<Projectile>(&mut app), 0);
            assert_eq!(puffs(&app) > 0, is_wet);
            let spitter = spawn(&mut app, Kind::Spitter, Vec2::new(250.0, 0.0));
            let after_the_blast = lost(&app, grunt);
            let mut spat = 0;
            for _ in 0..frames(3.5) {
                run_frames(&mut app, 1);
                spat += count::<Bolt>(&mut app);
            }
            let scalded = lost(&app, grunt) - after_the_blast;
            run_frames(&mut app, frames(3.0));
            assert_eq!(puffs(&app), 0);
            let after = lost(&app, grunt);
            let mut spat_later = 0;
            for _ in 0..frames(2.5) {
                run_frames(&mut app, 1);
                spat_later += count::<Bolt>(&mut app);
            }
            assert_eq!(lost(&app, grunt), after);
            assert!(app.world().get_entity(spitter).is_ok());
            assert!(spat_later > 0);
            (spat, scalded)
        };
        let (spat, scalded) = spat_and_hurt(true);
        assert_eq!(spat, 0);
        assert!(scalded >= 6.0 * SCALD_DAMAGE, "{scalded}");
        let (spat, scalded) = spat_and_hurt(false);
        assert!(spat > 0);
        assert_eq!(scalded, 0.0);
    }

    #[test]
    fn whatever_is_hot_turns_the_water_and_ice_it_meets_to_steam() {
        for hot in [Matter::Fire, Matter::Ember] {
            for cold in [Matter::Water, Matter::Ice] {
                let mut app = fight();
                lay(&mut app, cold, POOL, Vec2::splat(30.0));
                lay(&mut app, hot, POOL, Vec2::splat(10.0));
                run_frames(&mut app, 1);
                assert!(puffs(&app) > 0, "{hot:?} {cold:?}");
                assert_eq!(wet_cells(&app, POOL, 10.0), 0);
                assert!(wet_cells(&app, POOL + 24.0 * Vec2::X, 5.0) > 0);
                assert!(grains(&app).glowing.is_empty());
            }
        }
    }

    #[test]
    fn a_flask_thrown_together_with_a_bomb_steams() {
        let mut app = fight();
        spawn(&mut app, Kind::Brute, POOL + 60.0 * Vec2::X);
        cast(
            &mut app,
            &[Spell::DoubleCast, Spell::WaterFlask, Spell::Bomb],
            Vec2::ZERO,
        );
        run_frames(&mut app, 20);
        assert!(puffs(&app) > 0);
    }

    #[test]
    fn a_fire_eats_only_into_the_rim_of_a_puddle_and_what_lay_under_it_never_burns() {
        for fuel in [Matter::Oil, Matter::Slime, Matter::Grass] {
            let mut app = fight();
            lay(&mut app, fuel, POOL, Vec2::new(90.0, 20.0));
            lay(&mut app, Matter::Water, POOL, Vec2::splat(24.0));
            let start = POOL - 60.0 * Vec2::X;
            lay(&mut app, Matter::Ember, start, Vec2::new(4.0, 20.0));
            let mut has_steamed = false;
            for _ in 0..120 {
                run_frames(&mut app, 1);
                has_steamed |= puffs(&app) > 0;
                let mut burning = grains(&app).burning();
                assert!(burning.all(|(at, _)| at.x < POOL.x - 20.0), "{fuel:?}");
            }
            assert!(has_steamed, "{fuel:?}");
            assert!(wet_cells(&app, POOL, 8.0) > 40, "{fuel:?}");
        }
    }

    #[test]
    fn steam_hurts_every_enemy_in_it_at_a_steady_pace_and_never_the_player() {
        let mut app = fight();
        let player = player(&mut app);
        steam_at(&mut app, Vec2::ZERO);
        let mut enemies = vec![];
        for (index, kind) in [Kind::Grunt, Kind::Runner, Kind::Brute, Kind::Spitter]
            .into_iter()
            .enumerate()
        {
            let at = Vec2::new(-300.0, 150.0 * index as f32 - 200.0);
            enemies.push(spawn(&mut app, kind, at));
            steam_at(&mut app, at);
        }
        let at = Vec2::new(0.0, 300.0);
        enemies.push(app.world_mut().spawn(boss(STILL, 1000.0, at)).id());
        steam_at(&mut app, at);
        let beside = spawn(&mut app, Kind::Grunt, at + 150.0 * Vec2::X);
        run_frames(&mut app, frames(2.0));
        for enemy in enemies {
            let hits = lost(&app, enemy) / SCALD_DAMAGE;
            assert!((hits - 4.0).abs() <= 1.0, "{hits}");
        }
        assert_eq!(lost(&app, beside), 0.0);
        assert_eq!(lost(&app, player), 0.0);
    }

    #[test]
    fn steam_hurts_a_player_who_feels_it_at_the_pace_it_hurts_enemies() {
        for feels in [true, false] {
            let mut app = fight();
            app.insert_resource(PlayerFeels {
                steam: feels,
                ..default()
            });
            let player = player(&mut app);
            let grunt = spawn(&mut app, Kind::Grunt, Vec2::new(300.0, 0.0));
            for at in [Vec2::ZERO, Vec2::new(300.0, 0.0)] {
                steam_at(&mut app, at);
            }
            run_frames(&mut app, frames(2.0));
            assert!(lost(&app, grunt) > 0.0);
            let expected = if feels { lost(&app, grunt) } else { 0.0 };
            assert_eq!(lost(&app, player), expected);
        }
    }

    #[test]
    fn a_spitter_beside_the_steam_still_spits() {
        let mut app = fight();
        steam_at(&mut app, POOL);
        spawn(&mut app, Kind::Spitter, Vec2::new(0.0, 250.0));
        let spat = (0..frames(3.0)).any(|_| {
            run_frames(&mut app, 1);
            count::<Bolt>(&mut app) > 0
        });
        assert!(spat);
    }

    #[test]
    fn wands_fire_at_an_enemy_behind_steam() {
        let mut app = playing((rules, WandPlugin));
        let mut wands = app.world_mut().query::<&mut Wand>();
        let mut wand = wands.single_mut(app.world_mut()).unwrap();
        wand.put(0, Some(Spell::Spark));
        steam_at(&mut app, POOL);
        let behind = spawn(&mut app, Kind::Grunt, Vec2::new(240.0, 0.0));
        run_frames(&mut app, frames(3.0));
        assert!(lost(&app, behind) > 0.0);
    }

    #[test]
    fn ground_that_boiled_dry_keeps_count_of_what_lies_on_it() {
        let mut app = fight();
        for matter in [Matter::Grass, Matter::Oil, Matter::Water, Matter::Ice] {
            lay(&mut app, matter, POOL, Vec2::splat(20.0));
        }
        let mut grains = app.world_mut().resource_mut::<Grains>();
        let level = Level::default();
        let before = grains.lying.count();
        grains.boil_in_a_blast(&level, POOL, 60.0);
        assert_eq!(grains.lying.count() * 2, before);
        assert_eq!(grains.lying.removable(), grains.lying.count());
        let top = grains.lying.column(cell_at(POOL)).top().unwrap();
        assert_eq!(top.matter, Matter::Ash);
        while grains.lying.removable() > 0 {
            grains.lying.remove_oldest();
        }
        assert_eq!(grains.lying.count(), 0);
    }

    #[test]
    fn the_same_casts_make_the_same_steam_and_none_outlasts_the_fight() {
        let steam = || {
            let mut app = fight();
            spawn(&mut app, Kind::Brute, POOL + 60.0 * Vec2::X);
            for spells in [&[Spell::WaterFlask][..], &[Spell::FireTrail, Spell::Bomb]] {
                cast(&mut app, spells, Vec2::ZERO);
                run_frames(&mut app, 15);
            }
            let puffs = grains(&app).steam.thick();
            let seen: Vec<_> = puffs.map(|it| (it.at, it.water, it.age)).collect();
            (app, seen)
        };
        let (mut app, first) = steam();
        assert!(!first.is_empty());
        assert_eq!(first, steam().1);
        let mut next = app
            .world_mut()
            .resource_mut::<NextState<crate::gameplay::Phase>>();
        next.set(crate::gameplay::Phase::Break);
        run_frames(&mut app, 1);
        assert_eq!(puffs(&app), 0);
    }
}
