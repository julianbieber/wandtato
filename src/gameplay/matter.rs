//! Loose matter: small grains that are thrown about, slide, come to rest and pile up on
//! the ground until the fight ends or something stirs them again. Some kinds burn, and fire
//! hurts bodies.

mod arcs;
mod casting;
mod drawing;
mod fire;
mod ice;
mod lying;
mod shining;
mod shock;
mod steam;
mod stirring;
mod throwing;
mod water;

use std::f32::consts::TAU;

use bevy::{
    platform::collections::{HashMap, HashSet},
    prelude::*,
};

use super::{Phase, Step, arena::Level, levels::open_level, meadow::Meadow};
use lying::Lying;
use steam::Steam;

const MOST_IN_THE_AIR: usize = 10_000;
const MOST_AT_REST: usize = 40_000;

const GRAVITY: f32 = 520.0;
const LEAST_HOP: f32 = 25.0;
const KEPT_ON_TOUCHDOWN: f32 = 0.75;
const KEPT_ON_BOUNCE: f32 = 0.55;
const SLOWEST: f32 = 6.0;
const EMBERS_GLOW_FOR: f32 = 4.0;
const FIRE_BURNS_FOR: f32 = 3.0;
const COOLEST_THROWN: f32 = 0.35;
const MOST_CHECKED_FOR_SLIDING: usize = 1500;
const MOST_SLIDING_AROUND_A_CELL: usize = 9;
const SLIDING_SPEED: f32 = 30.0;

const CLOD_SIZE: f32 = 4.0;
const LOOSENESS: f32 = 0.13;

/// Throws matter where bodies are hit and killed, shots explode and shots end, and stirs
/// what lies where shots explode, bodies walk and shots fly low. Lets spells spill oil and
/// water, drop embers, blow matter away and freeze water to ice. Grows the grass of every
/// level, lets fire spread and hurts who stands in it, slows enemies that stand in water, and
/// holds them where it freezes and lets them slide on ice. Lets lightning run through water,
/// where it hurts them. Boils water and ice away where fire, embers and explosions meet them,
/// and hurts enemies in the steam. [`PlayerFeels`] says which of these the player shares.
pub struct MatterPlugin;

impl Plugin for MatterPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlayerFeels>().add_plugins((
            move_grains,
            grow_grass,
            throwing::listen,
            stirring::stir,
            casting::cast,
            fire::burn,
            water::wade,
            shock::shock,
            steam::scald,
        ));
    }
}

/// Which surfaces affect the player in the way they affect enemies. None by default.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PlayerFeels {
    pub water: bool,
    pub ice: bool,
    pub lightning: bool,
    pub steam: bool,
}

/// Shows matter, lets fire shine and shows lightning in water. Needs [`MatterPlugin`], a
/// renderer and [`LightPlugin`].
///
/// [`LightPlugin`]: super::light::LightPlugin
pub struct MatterLooksPlugin;

impl Plugin for MatterLooksPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((drawing::draw, shining::shine, arcs::strike_arcs));
    }
}

fn grow_grass(app: &mut App) {
    app.add_systems(
        OnEnter(Phase::Fighting),
        (|level: Res<Level>, mut grains: ResMut<Grains>| {
            grains.clear();
            for meadow in level.meadows() {
                grains.grow(meadow, &level);
            }
        })
        .after(open_level),
    );
}

fn move_grains(app: &mut App) {
    app.init_resource::<Grains>()
        .add_systems(
            Update,
            (|time: Res<Time>, level: Res<Level>, mut grains: ResMut<Grains>| {
                grains.pass(time.delta_secs(), &level);
            })
            .in_set(Step::Move),
        )
        .add_systems(OnExit(Phase::Fighting), |mut grains: ResMut<Grains>| {
            grains.clear()
        });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Matter {
    Blood,
    Ember,
    Ash,
    Earth,
    Chip,
    Slime,
    Grass,
    Fire,
    Oil,
    Water,
    Ice,
}

struct Traits {
    color: Srgba,
    weight: f32,
    grip: f32,
    spring: f32,
    steepest: usize,
    clod: usize,
    fuel: Option<f32>,
    clings: bool,
}

impl Matter {
    const ALL: [Self; 11] = [
        Self::Blood,
        Self::Ember,
        Self::Ash,
        Self::Earth,
        Self::Chip,
        Self::Slime,
        Self::Grass,
        Self::Fire,
        Self::Oil,
        Self::Water,
        Self::Ice,
    ];

    fn glows_for(self) -> Option<f32> {
        match self {
            Self::Ember => Some(EMBERS_GLOW_FOR),
            Self::Fire => Some(FIRE_BURNS_FOR),
            _ => None,
        }
    }

    fn lets_fire_through(self) -> bool {
        matches!(self, Self::Ash | Self::Blood)
    }

    fn traits(self) -> Traits {
        match self {
            Self::Blood => Traits {
                color: Srgba::rgb(0.72, 0.05, 0.04),
                weight: 1.0,
                grip: 420.0,
                spring: 0.0,
                steepest: 1,
                clod: 6,
                fuel: None,
                clings: false,
            },
            Self::Ember | Self::Ash => Traits {
                color: Srgba::rgb(0.2, 0.19, 0.19),
                weight: 0.6,
                grip: 170.0,
                spring: 0.35,
                steepest: 1,
                clod: 1,
                fuel: None,
                clings: false,
            },
            Self::Earth => Traits {
                color: Srgba::rgb(0.6, 0.45, 0.3),
                weight: 1.3,
                grip: 380.0,
                spring: 0.15,
                steepest: 2,
                clod: 14,
                fuel: None,
                clings: false,
            },
            Self::Chip => Traits {
                color: Srgba::rgb(0.68, 0.67, 0.66),
                weight: 1.8,
                grip: 230.0,
                spring: 0.5,
                steepest: 3,
                clod: 1,
                fuel: None,
                clings: false,
            },
            Self::Slime => Traits {
                color: Srgba::rgb(0.56, 0.38, 0.72),
                weight: 1.2,
                grip: 480.0,
                spring: 0.0,
                steepest: 1,
                clod: 5,
                fuel: Some(1.0),
                clings: true,
            },
            Self::Grass => Traits {
                color: Srgba::rgb(0.66, 0.58, 0.32),
                weight: 0.5,
                grip: 300.0,
                spring: 0.0,
                steepest: 2,
                clod: 4,
                fuel: Some(0.5),
                clings: true,
            },
            Self::Fire => Traits {
                color: Srgba::rgb(1.0, 0.45, 0.08),
                weight: 0.6,
                grip: 300.0,
                spring: 0.0,
                steepest: 1,
                clod: 3,
                fuel: None,
                clings: true,
            },
            Self::Oil => Traits {
                color: Srgba::rgb(0.2, 0.17, 0.26),
                weight: 1.2,
                grip: 480.0,
                spring: 0.0,
                steepest: 1,
                clod: 5,
                fuel: Some(2.0),
                clings: true,
            },
            Self::Water => Traits {
                color: Srgba::rgb(0.2, 0.5, 0.95),
                weight: 1.1,
                grip: 420.0,
                spring: 0.0,
                steepest: 1,
                clod: 5,
                fuel: None,
                clings: true,
            },
            Self::Ice => Traits {
                color: Srgba::rgb(0.5, 0.8, 1.0),
                weight: 1.3,
                grip: 200.0,
                spring: 0.35,
                steepest: 1,
                clod: 2,
                fuel: None,
                clings: true,
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Grain {
    matter: Matter,
    shade: u8,
}

struct Flying {
    grain: Grain,
    at: Vec2,
    velocity: Vec2,
    height: f32,
    rise: f32,
    heat: f32,
}

impl Flying {
    fn is_up(&self) -> bool {
        self.height > 0.0 || self.rise > 0.0
    }

    fn pass(&mut self, seconds: f32, level: &Level) {
        let traits = self.grain.matter.traits();
        if self.is_up() {
            self.velocity *= (-seconds / traits.weight).exp();
            self.rise -= GRAVITY * seconds;
            self.height += self.rise * seconds;
            if self.height <= 0.0 {
                self.touch_down(traits.spring);
            }
        } else {
            let speed = self.velocity.length();
            self.velocity *= (1.0 - traits.grip * seconds / speed.max(f32::EPSILON)).max(0.0);
        }
        self.at += self.velocity * seconds;
        self.stay_inside(level);
        self.cool(seconds);
    }

    fn touch_down(&mut self, spring: f32) {
        self.height = 0.0;
        self.velocity *= KEPT_ON_TOUCHDOWN;
        let hop = -self.rise * spring;
        self.rise = if hop > LEAST_HOP { hop } else { 0.0 };
    }

    fn stay_inside(&mut self, level: &Level) {
        let inside = level.clamp(self.at, lying::CELL / 2.0);
        if let Some(back) = (inside - self.at).try_normalize() {
            self.at = inside;
            if self.velocity.dot(back) < 0.0 {
                self.velocity = self.velocity.reflect(back) * KEPT_ON_BOUNCE;
            }
        }
    }

    fn cool(&mut self, seconds: f32) {
        if let Some(glows_for) = self.grain.matter.glows_for() {
            self.heat -= seconds / glows_for;
            if self.heat <= 0.0 {
                self.grain.matter = Matter::Ash;
            }
        }
    }

    fn rests(&self) -> bool {
        !self.is_up() && self.velocity.length_squared() < SLOWEST * SLOWEST
    }
}

struct Glowing {
    cell: IVec2,
    matter: Matter,
    heat: f32,
}

struct Throw {
    matter: Matter,
    count: usize,
    from: Vec2,
    within: f32,
    push: Vec2,
    outward: f32,
    scatter: f32,
    rise: f32,
}

#[derive(Resource, Default)]
pub struct Grains {
    flying: Vec<Flying>,
    glowing: Vec<Glowing>,
    frozen: HashMap<IVec2, f32>,
    just_frozen: HashSet<IVec2>,
    lying: Lying,
    steam: Steam,
    dice: Dice,
}

impl Grains {
    fn throw(&mut self, level: &Level, throw: Throw) {
        let Throw { matter, from, .. } = throw;
        let Traits { weight, clod, .. } = matter.traits();
        let ease = weight.sqrt().recip();
        let mut left = throw.count.min(self.room());
        while left > 0 {
            let off = self.dice.in_circle();
            let at = from + off * throw.within;
            let velocity = throw.push * self.dice.between(0.15, 1.0)
                + off.normalize_or_zero() * throw.outward * self.dice.between(0.45, 1.0)
                + self.dice.in_circle() * throw.scatter;
            let rise = throw.rise * self.dice.between(0.3, 1.0);
            let together = left.min(1 + self.dice.next() as usize % (2 * clod - 1));
            left -= together;
            for _ in 0..together {
                let loose = 1.0 + LOOSENESS * self.dice.between(-1.0, 1.0);
                let aside = self.dice.in_circle() * velocity.length() * LOOSENESS / 2.0;
                self.flying.push(Flying {
                    grain: Grain {
                        matter,
                        shade: self.dice.byte(),
                    },
                    at: level.clamp(at + self.dice.in_circle() * CLOD_SIZE, lying::CELL / 2.0),
                    velocity: (velocity * loose + aside) * ease,
                    height: 0.0,
                    rise: rise * loose * ease,
                    heat: self.dice.between(COOLEST_THROWN, 1.0),
                });
            }
        }
    }

    fn pass(&mut self, seconds: f32, level: &Level) {
        self.thaw(seconds);
        self.steam.pass(seconds);
        let Self {
            flying,
            glowing,
            frozen,
            lying,
            ..
        } = self;
        flying.retain_mut(|flying| {
            let heading = flying.velocity.normalize_or(Vec2::X);
            flying.pass(seconds, level);
            if !flying.rests() {
                return true;
            }
            let cell = lying.rest(flying.grain, flying.at, heading, level);
            let matter = flying.grain.matter;
            if matter.glows_for().is_some()
                && let Some(cell) = cell
            {
                let heat = flying.heat;
                glowing.push(Glowing { cell, matter, heat });
            }
            if matter == Matter::Ice
                && let Some(cell) = cell
            {
                frozen.entry(cell).or_insert(ice::LASTS);
            }
            false
        });
        let mut boiling = Vec::new();
        glowing.retain_mut(|it| {
            it.heat -= seconds / it.matter.glows_for().unwrap_or(f32::EPSILON);
            let meets_water = lying.column(it.cell).is_wet_or_icy();
            if meets_water {
                boiling.push(it.cell);
            }
            let is_out = it.heat <= 0.0 || meets_water;
            if is_out {
                lying.turn_to_ash(it.cell, it.matter);
            }
            !is_out
        });
        self.boil_around(&boiling);
        while self.lying.removable() > MOST_AT_REST {
            self.lying.remove_oldest();
        }
        self.spread_fire(seconds);
        self.slide_apart(level);
    }

    fn slide_apart(&mut self, level: &Level) {
        for _ in 0..self.lying.disturbed().min(MOST_CHECKED_FOR_SLIDING) {
            if self.room() < MOST_SLIDING_AROUND_A_CELL {
                return;
            }
            let Some(disturbed) = self.lying.next_disturbed() else {
                return;
            };
            for (cell, _) in lying::cells_within(lying::centre_of(disturbed), 1.5 * lying::CELL) {
                if let Some(to) = self.lying.slide_from(cell, level) {
                    let down = (to - cell).as_vec2().normalize();
                    self.lift(cell, lying::centre_of(to), |_, _| {
                        (down * SLIDING_SPEED, 0.0)
                    });
                }
            }
        }
    }

    fn room(&self) -> usize {
        MOST_IN_THE_AIR.saturating_sub(self.flying.len())
    }

    fn lift(&mut self, cell: IVec2, at: Vec2, push: impl FnOnce(Matter, &mut Dice) -> (Vec2, f32)) {
        if self.room() == 0 {
            return;
        }
        let Some(grain) = self.lying.lift(cell) else {
            return;
        };
        let (velocity, rise) = push(grain.matter, &mut self.dice);
        let heat = self.stop_glowing(cell, grain.matter);
        self.flying.push(Flying {
            grain,
            at,
            velocity,
            height: 0.0,
            rise,
            heat,
        });
    }

    fn stop_glowing(&mut self, cell: IVec2, matter: Matter) -> f32 {
        if matter.glows_for().is_none() {
            return 0.0;
        }
        let mut glowing = self.glowing.iter();
        glowing
            .position(|it| it.cell == cell && it.matter == matter)
            .map_or(0.0, |index| self.glowing.swap_remove(index).heat)
    }

    fn grow(&mut self, meadow: &Meadow, level: &Level) {
        let is_all_open = level.has_room(meadow.at, meadow.radius);
        for (cell, off) in lying::cells_within(meadow.at, meadow.radius) {
            if self.dice.between(0.0, 1.0) < meadow.density(off)
                && (is_all_open || level.has_room(lying::centre_of(cell), lying::CELL))
            {
                let grass = Grain {
                    matter: Matter::Grass,
                    shade: self.dice.byte(),
                };
                self.lying.grow(grass, cell);
            }
        }
    }

    fn clear(&mut self) {
        self.flying.clear();
        self.glowing.clear();
        self.frozen.clear();
        self.just_frozen.clear();
        self.steam.clear();
        self.lying.clear();
    }
}

struct Dice(u32);

impl Default for Dice {
    fn default() -> Self {
        Self(0x9e37_79b9)
    }
}

impl Dice {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    fn byte(&mut self) -> u8 {
        (self.next() >> 24) as u8
    }

    fn between(&mut self, least: f32, most: f32) -> f32 {
        least + (most - least) * (self.next() >> 8) as f32 / (1 << 24) as f32
    }

    fn in_circle(&mut self) -> Vec2 {
        let angle = self.between(0.0, TAU);
        Vec2::from_angle(angle) * self.between(0.0, 1.0).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        Pause,
        bolt::{BoltPlugin, bolt},
        combat::{CombatPlugin, Hit},
        enemy::{Enemy, EnemyPlugin, Kind, enemy_of_kind},
        player::{Player, PlayerPlugin},
        projectile::{ProjectilePlugin, release},
        spell::{Spell, next_cast},
        testing::{playing, run_frames},
    };

    const AT: Vec2 = Vec2::new(300.0, 100.0);
    const FRAME: f32 = 1.0 / 60.0;

    fn fight() -> App {
        playing((
            CombatPlugin,
            EnemyPlugin,
            ProjectilePlugin,
            BoltPlugin,
            move_grains,
            throwing::listen,
        ))
    }

    fn player_under_fire() -> App {
        playing((
            CombatPlugin,
            PlayerPlugin,
            BoltPlugin,
            move_grains,
            throwing::listen,
        ))
    }

    fn grains(app: &App) -> &Grains {
        app.world().resource::<Grains>()
    }

    fn enemy_at(app: &mut App, kind: Kind, health: f32, position: Vec2) -> Entity {
        let still = Enemy {
            speed: 0.0,
            damage: 0.0,
        };
        app.world_mut()
            .spawn(enemy_of_kind(kind, still, health, position))
            .id()
    }

    fn hit(app: &mut App, entity: Entity, damage: f32) {
        app.world_mut().trigger(Hit { entity, damage });
        app.world_mut().flush();
    }

    fn shoot(app: &mut App, spell: Spell, from: Vec2, direction: Vec2) {
        let cast = next_cast(&[Some(spell)], 0).unwrap();
        release(
            cast.shots,
            from,
            direction,
            &Level::default(),
            &mut app.world_mut().commands(),
        );
        run_frames(app, 1);
    }

    fn flying(app: &App, matter: Matter) -> Vec<&Flying> {
        let flying = grains(app).flying.iter();
        flying.filter(|it| it.grain.matter == matter).collect()
    }

    fn drift(flying: &[&Flying]) -> Vec2 {
        flying.iter().map(|it| it.velocity).sum::<Vec2>() / flying.len() as f32
    }

    fn thrown(matter: Matter, count: usize, from: Vec2) -> Grains {
        let mut grains = Grains::default();
        grains.throw(
            &Level::default(),
            Throw {
                matter,
                count,
                from,
                within: 10.0,
                push: Vec2::ZERO,
                outward: 250.0,
                scatter: 50.0,
                rise: 100.0,
            },
        );
        grains
    }

    fn settle(grains: &mut Grains) {
        for _ in 0..600 {
            grains.pass(FRAME, &Level::default());
        }
        assert!(grains.flying.is_empty());
    }

    fn set<S: States + bevy::state::state::FreelyMutableState>(app: &mut App, state: S) {
        app.world_mut().resource_mut::<NextState<S>>().set(state);
        run_frames(app, 1);
    }

    #[test]
    fn a_hit_throws_blood_away_from_the_shot() {
        for direction in [Vec2::X, Vec2::NEG_Y, Vec2::new(-0.6, 0.8)] {
            let mut app = fight();
            enemy_at(&mut app, Kind::Grunt, 100.0, AT);
            shoot(&mut app, Spell::Spark, AT - 72.0 * direction, direction);
            let blood = flying(&app, Matter::Blood);
            assert!(blood.len() > 10);
            assert!(
                drift(&blood).normalize().dot(direction) > 0.8,
                "{direction}"
            );
        }
    }

    #[test]
    fn a_harder_hit_throws_more_blood_and_a_kill_more_still() {
        let blood = |damage| {
            let mut app = fight();
            let enemy = enemy_at(&mut app, Kind::Grunt, 30.0, AT);
            hit(&mut app, enemy, damage);
            flying(&app, Matter::Blood).len()
        };
        assert!(blood(5.0) > 0);
        assert!(blood(20.0) > blood(5.0));
        assert!(blood(30.0) > 2 * blood(20.0));
    }

    #[test]
    fn a_larger_body_bursts_into_more() {
        let blood = |kind| {
            let mut app = fight();
            let enemy = enemy_at(&mut app, kind, 1.0, AT);
            hit(&mut app, enemy, 10.0);
            flying(&app, Matter::Blood).len()
        };
        assert!(blood(Kind::Runner) < blood(Kind::Grunt));
        assert!(blood(Kind::Grunt) < blood(Kind::Brute));
    }

    #[test]
    fn a_bolt_throws_the_players_blood_onwards() {
        let mut app = player_under_fire();
        app.world_mut()
            .spawn(bolt(10.0, Vec2::new(-30.0, 0.0), Vec2::ZERO));
        run_frames(&mut app, 1);
        let mut players = app.world_mut().query_filtered::<(), With<Player>>();
        assert_eq!(players.iter(app.world()).count(), 1);
        assert!(drift(&flying(&app, Matter::Blood)).x > 50.0);
    }

    #[test]
    fn a_bomb_throws_earth_chips_and_embers_outward_on_all_sides() {
        let mut app = fight();
        enemy_at(&mut app, Kind::Grunt, 100.0, AT);
        shoot(&mut app, Spell::Bomb, AT - 15.0 * Vec2::X, Vec2::X);
        for matter in [Matter::Earth, Matter::Chip, Matter::Ember] {
            let thrown = flying(&app, matter);
            let centre = thrown.iter().map(|it| it.at).sum::<Vec2>() / thrown.len() as f32;
            let outward = |it: &&&Flying| it.velocity.dot(it.at - centre) > 0.0;
            assert!(thrown.iter().filter(outward).count() * 10 > thrown.len() * 9);
            for side in [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y] {
                assert!(thrown.iter().any(|it| it.velocity.dot(side) > 100.0));
            }
        }
    }

    #[test]
    fn a_bomb_blows_away_what_lies_there() {
        let mut app = fight();
        let beside = AT + 40.0 * Vec2::Y;
        let grain = Grain {
            matter: Matter::Blood,
            shade: 0,
        };
        let mut all = app.world_mut().resource_mut::<Grains>();
        all.lying
            .rest(grain, beside, Vec2::X, &Level::default())
            .unwrap();
        enemy_at(&mut app, Kind::Grunt, 100.0, AT);
        shoot(&mut app, Spell::Bomb, AT - 15.0 * Vec2::X, Vec2::X);
        let cell = lying::cell_at(beside);
        assert_eq!(grains(&app).lying.column(cell).height(), 0);
        assert!(!flying(&app, Matter::Blood).is_empty());
    }

    #[test]
    fn what_ends_at_the_edge_throws_chips_back() {
        let edge = Level::default().clamp(Vec2::new(1e6, 0.0), 0.0);
        let mut app = fight();
        shoot(&mut app, Spell::Spark, edge - 10.0 * Vec2::X, Vec2::X);
        run_frames(&mut app, 1);
        let from_spark = flying(&app, Matter::Chip);
        assert!(!from_spark.is_empty());
        assert!(drift(&from_spark).x < -50.0);

        let mut app = player_under_fire();
        let mut players = app
            .world_mut()
            .query_filtered::<&mut Transform, With<Player>>();
        let mut player = players.single_mut(app.world_mut()).unwrap();
        player.translation = (edge - 200.0 * Vec2::X).extend(0.0);
        app.world_mut().spawn(bolt(1.0, edge - Vec2::X, edge));
        run_frames(&mut app, 2);
        assert!(!flying(&app, Matter::Chip).is_empty());
    }

    #[test]
    fn a_shot_that_ends_in_a_body_throws_no_chips() {
        let mut app = fight();
        enemy_at(&mut app, Kind::Grunt, 100.0, AT);
        shoot(&mut app, Spell::Spark, AT - 60.0 * Vec2::X, Vec2::X);
        assert!(!flying(&app, Matter::Blood).is_empty());
        assert!(flying(&app, Matter::Chip).is_empty());
    }

    #[test]
    fn thrown_grains_slide_to_a_stop_around_where_they_came_from() {
        for matter in Matter::ALL {
            let mut grains = thrown(matter, 2000, AT);
            settle(&mut grains);
            let cells: Vec<Vec2> = grains.lying.cells().map(lying::centre_of).collect();
            assert_eq!(cells.len(), 2000);
            let mean = cells.iter().sum::<Vec2>() / cells.len() as f32;
            assert!(mean.distance(AT) < 12.0, "{matter:?} {mean}");
            let near = cells.iter().filter(|at| at.distance(AT) < 20.0).count();
            assert!(near < cells.len() / 4, "{matter:?} {near}");
        }
    }

    #[test]
    fn grains_bounce_off_the_edge_and_never_lie_beyond_it() {
        let corner = Level::default().clamp(Vec2::splat(1e6), 0.0);
        let mut grains = thrown(Matter::Chip, 2000, corner - 5.0);
        for _ in 0..600 {
            grains.pass(FRAME, &Level::default());
            let inside = |at: Vec2| at.abs().cmple(corner).all();
            assert!(grains.flying.iter().all(|it| inside(it.at)));
        }
        let cells: Vec<Vec2> = grains.lying.cells().map(lying::centre_of).collect();
        assert_eq!(cells.len(), 2000);
        assert!(cells.iter().all(|at| at.abs().cmplt(corner).all()));
        assert!(cells.iter().any(|at| at.distance(corner) > 60.0));
    }

    #[test]
    fn embers_glow_where_they_come_to_rest_and_cool_to_ash() {
        let mut grains = thrown(Matter::Ember, 200, AT);
        let lie = |grains: &Grains, matter| {
            let mut tops = grains.lying.cells().map(|cell| grains.lying.column(cell));
            tops.any(|column| column.top().is_some_and(|it| it.matter == matter))
        };
        while !grains.flying.is_empty() {
            grains.pass(FRAME, &Level::default());
        }
        assert!(!grains.glowing.is_empty());
        assert!(lie(&grains, Matter::Ember));
        for _ in 0..(EMBERS_GLOW_FOR / FRAME) as usize {
            grains.pass(FRAME, &Level::default());
        }
        assert!(grains.glowing.is_empty());
        assert!(!lie(&grains, Matter::Ember));
        assert!(lie(&grains, Matter::Ash));
    }

    #[test]
    fn beyond_the_limit_the_oldest_at_rest_go_first() {
        let mut grains = thrown(Matter::Blood, 1000, -AT);
        settle(&mut grains);
        while grains.lying.count() < MOST_AT_REST {
            let more = thrown(Matter::Earth, MOST_IN_THE_AIR, AT);
            grains.flying.extend(more.flying);
            settle(&mut grains);
        }
        assert_eq!(grains.lying.count(), MOST_AT_REST);
        assert!(grains.lying.cells().all(|cell| cell.x > 0));
    }

    #[test]
    fn matter_stands_still_while_paused_and_is_gone_when_the_fight_ends() {
        for end in [Phase::Break, Phase::Won, Phase::Lost] {
            let mut app = fight();
            let enemy = enemy_at(&mut app, Kind::Grunt, 1.0, AT);
            hit(&mut app, enemy, 10.0);
            set(&mut app, Pause::Paused);
            let places =
                |app: &App| -> Vec<Vec2> { grains(app).flying.iter().map(|it| it.at).collect() };
            let before = places(&app);
            run_frames(&mut app, 5);
            assert!(!before.is_empty());
            assert_eq!(places(&app), before);

            set(&mut app, Pause::Running);
            run_frames(&mut app, 50);
            assert!(grains(&app).lying.count() > 0);
            set(&mut app, end);
            assert!(grains(&app).flying.is_empty());
            assert_eq!(grains(&app).lying.count(), 0, "{end:?}");
        }
    }
}
