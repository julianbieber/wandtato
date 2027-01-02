//! What in a fight moves matter that already lies on the ground, and where it goes.

use std::f32::consts::TAU;

use bevy::{ecs::entity::EntityHashMap, prelude::*};

use super::{
    GRAVITY, Grains, KEPT_ON_TOUCHDOWN, MOST_IN_THE_AIR, Matter,
    lying::{CELL, cells_within},
};
use crate::gameplay::{
    Step, arena::Level, bolt::Bolt, combat::Radius, enemy::Enemy, player::Player,
    projectile::Projectile,
};

const SECTORS: usize = 128;
const NEAREST_RIM: f32 = 1.0;
const FARTHEST_RIM: f32 = 1.45;
const LEAST_RISE: f32 = 70.0;
const MOST_RISE: f32 = 150.0;
const ASTRAY: f32 = 0.15;

/// How much of the room in the air only blasts may use.
pub const LEFT_FOR_BLASTS: usize = MOST_IN_THE_AIR / 2;
const FOOT: f32 = 0.8;
const LIGHTNESS: f32 = 90.0;
const WIDEST_RIDGE: f32 = 14.0;
const DRAGGED_ALONG: f32 = 0.35;

const LOWEST_HEAP: usize = 2;
const PASSED_PER_GRAIN: f32 = 50.0;
const DRAFT: f32 = 90.0;

const LEAST_SWEPT: f32 = 110.0;
const MOST_SWEPT: f32 = 220.0;

pub fn stir(app: &mut App) {
    app.add_systems(Update, stir_along.in_set(Step::Fire));
}

type Bodies<'w, 's> =
    Query<'w, 's, (Entity, &'static Transform, &'static Radius), Or<(With<Player>, With<Enemy>)>>;
type Shots<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static Transform, &'static Radius),
    Or<(With<Projectile>, With<Bolt>)>,
>;

fn stir_along(
    bodies: Bodies,
    shots: Shots,
    mut grains: ResMut<Grains>,
    mut places: Local<EntityHashMap<Vec2>>,
) {
    let before = std::mem::take(&mut *places);
    let mut moved_from = |entity, at: &Transform| {
        let at = at.translation.truncate();
        places.insert(entity, at);
        let from = before.get(&entity).copied()?;
        (from != at).then_some((from, at))
    };
    for (entity, at, radius) in &bodies {
        if let Some((from, to)) = moved_from(entity, at) {
            grains.tread(from, to, radius.0);
        }
    }
    for (entity, at, radius) in &shots {
        if let Some((from, to)) = moved_from(entity, at) {
            grains.draw_along(from, to, radius.0);
        }
    }
}

impl Grains {
    pub(super) fn reached_by_a_blast(
        &self,
        level: &Level,
        centre: Vec2,
        reach: f32,
    ) -> Vec<(IVec2, Vec2)> {
        let free: [f32; SECTORS] = std::array::from_fn(|sector| {
            let direction = Vec2::from_angle((sector as f32 + 0.5) * TAU / SECTORS as f32);
            level
                .wall_between(centre, centre + direction * reach)
                .map_or(reach, |wall| wall.distance(centre))
        });
        let mut reached: Vec<_> = cells_within(centre, reach)
            .filter(|(cell, off)| {
                let turn = off.to_angle().rem_euclid(TAU) / TAU;
                let sector = (turn * SECTORS as f32) as usize % SECTORS;
                off.length() <= free[sector] && self.lying.column(*cell).top().is_some()
            })
            .collect();
        reached.sort_by(|(_, a), (_, b)| a.length_squared().total_cmp(&b.length_squared()));
        reached
    }

    pub(super) fn blow_away(&mut self, level: &Level, centre: Vec2, reach: f32) {
        for (cell, off) in self.reached_by_a_blast(level, centre, reach) {
            for _ in 0..self.lying.column(cell).height() {
                self.lift(cell, centre + off, |matter, dice| {
                    let goal = reach * dice.between(NEAREST_RIM, FARTHEST_RIM);
                    let rise = dice.between(LEAST_RISE, MOST_RISE);
                    let outward = off.normalize_or(Vec2::X) + dice.in_circle() * ASTRAY;
                    let speed = speed_to_get(goal - off.length(), matter, rise);
                    (outward.normalize() * speed, rise)
                });
            }
        }
    }

    fn tread(&mut self, from: Vec2, to: Vec2, radius: f32) {
        let foot = radius * FOOT;
        let heading = (to - from).normalize_or(Vec2::X);
        let chance = 1.0 - (-from.distance(to) * radius / LIGHTNESS).exp();
        for (cell, off) in cells_within(to, foot) {
            for _ in 0..self.lying.column(cell).height() {
                let top = self.lying.column(cell).top();
                if top.is_some_and(|grain| grain.matter.traits().clings)
                    || self.room() <= LEFT_FOR_BLASTS
                    || self.dice.between(0.0, 1.0) > chance
                {
                    break;
                }
                self.lift(cell, to + off, |matter, dice| {
                    let beside = heading.perp().dot(off);
                    let aside = heading.perp() * beside.signum() + heading * DRAGGED_ALONG;
                    let way = foot - beside.abs() + dice.between(0.0, WIDEST_RIDGE);
                    (aside * (2.0 * matter.traits().grip * way).sqrt(), 0.0)
                });
            }
        }
    }

    fn draw_along(&mut self, from: Vec2, to: Vec2, radius: f32) {
        let way = to - from;
        let length = way.length();
        let heading = way / length;
        let chance = 1.0 - (-length / PASSED_PER_GRAIN).exp();
        let middle = from.midpoint(to);
        for (cell, off) in cells_within(middle, length / 2.0 + radius) {
            let is_below = heading.perp().dot(off).abs() < radius;
            if is_below
                && self.lying.column(cell).height() >= LOWEST_HEAP
                && self.room() > LEFT_FOR_BLASTS
                && self.dice.between(0.0, 1.0) < chance
            {
                self.lift(cell, middle + off, |_, dice| {
                    let velocity = (heading + dice.in_circle()) * DRAFT;
                    (velocity, dice.between(LEAST_RISE, MOST_RISE))
                });
            }
        }
    }

    pub(super) fn sweep(&mut self, from: Vec2, to: Vec2, radius: f32) {
        let heading = (to - from).normalize_or(Vec2::X);
        let middle = from.midpoint(to);
        for (cell, off) in cells_within(middle, from.distance(to) / 2.0 + radius) {
            if heading.perp().dot(off).abs() >= radius {
                continue;
            }
            for _ in 0..self.lying.column(cell).height() {
                if self.room() <= LEFT_FOR_BLASTS {
                    return;
                }
                self.lift(cell, middle + off, |matter, dice| {
                    let rise = dice.between(LEAST_RISE, MOST_RISE);
                    let onward = heading + dice.in_circle() * ASTRAY;
                    let way = dice.between(LEAST_SWEPT, MOST_SWEPT);
                    (onward.normalize() * speed_to_get(way, matter, rise), rise)
                });
            }
        }
    }
}

fn speed_to_get(way: f32, matter: Matter, rise: f32) -> f32 {
    let traits = matter.traits();
    let slowed = (-2.0 * rise / GRAVITY / traits.weight).exp();
    let flown = traits.weight * (1.0 - slowed);
    let slid = (KEPT_ON_TOUCHDOWN * slowed).powi(2) / (2.0 * traits.grip);
    ((flown * flown + 4.0 * slid * way.max(CELL)).sqrt() - flown) / (2.0 * slid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        bolt::bolt,
        enemy::{Kind, enemy_of_kind},
        matter::{
            Glowing, Grain,
            lying::{cell_at, centre_of},
            move_grains,
        },
        testing::{playing, run_frames},
    };

    const FRAME: f32 = 1.0 / 60.0;

    fn covered(matter: Matter, layers: usize, corner: Vec2, size: Vec2) -> Grains {
        let mut grains = Grains::default();
        let first = cell_at(corner);
        let last = cell_at(corner + size);
        for _ in 0..layers {
            for y in first.y..last.y {
                for x in first.x..last.x {
                    let at = centre_of(IVec2::new(x, y));
                    let grain = Grain { matter, shade: 0 };
                    grains.lying.rest(grain, at, Vec2::X, &Level::default());
                }
            }
        }
        grains
    }

    fn settle(grains: &mut Grains, level: &Level) {
        for _ in 0..600 {
            grains.pass(FRAME, level);
        }
        assert!(grains.flying.is_empty());
        assert_eq!(grains.lying.disturbed(), 0);
    }

    fn lying_within(grains: &Grains, at: Vec2, reach: f32) -> usize {
        let cells = cells_within(at, reach);
        cells
            .map(|(cell, _)| grains.lying.column(cell).height())
            .sum()
    }

    fn assert_holds(grains: &Grains, level: &Level) {
        let steep = grains
            .lying
            .cells()
            .find(|cell| grains.lying.slide_from(*cell, level).is_some());
        assert_eq!(steep, None);
    }

    #[test]
    fn a_blast_clears_a_crater_and_leaves_a_rim() {
        let level = Level::default();
        for matter in Matter::ALL {
            let mut grains = covered(matter, 1, Vec2::splat(-150.0), Vec2::splat(300.0));
            let count = grains.lying.count();
            let ring = |grains: &Grains| {
                lying_within(grains, Vec2::ZERO, 105.0) - lying_within(grains, Vec2::ZERO, 70.0)
            };
            let (inside, around) = (lying_within(&grains, Vec2::ZERO, 60.0), ring(&grains));
            grains.blow_away(&level, Vec2::ZERO, 70.0);
            assert_eq!(lying_within(&grains, Vec2::ZERO, 69.0), 0);
            settle(&mut grains, &level);
            assert_eq!(grains.lying.count(), count);
            let left = lying_within(&grains, Vec2::ZERO, 60.0);
            assert!(left * 10 < inside, "{matter:?} {left} of {inside}");
            assert!(ring(&grains) * 10 > around * 13, "{matter:?}");
            assert_holds(&grains, &level);
        }
    }

    #[test]
    fn a_blast_moves_nothing_behind_a_wall() {
        let level = Level::with_a_wall_from_100_to_160_open_around_y_250();
        let mut grains = Grains::default();
        let places = [Vec2::new(80.0, 0.0), Vec2::new(180.0, 0.0)];
        for at in places {
            let matter = Matter::Earth;
            grains
                .lying
                .rest(Grain { matter, shade: 0 }, at, Vec2::X, &level);
        }
        grains.blow_away(&level, Vec2::new(60.0, 0.0), 150.0);
        let heights = places.map(|at| grains.lying.column(cell_at(at)).height());
        assert_eq!(heights, [0, 1]);
    }

    fn left_by_a_walk(radius: f32, beside: f32) -> f32 {
        let area = Vec2::new(-100.0, -60.0);
        let mut grains = covered(Matter::Earth, 2, area, Vec2::new(200.0, 120.0));
        let count = grains.lying.count();
        let there = |grains: &Grains| lying_within(grains, Vec2::new(0.0, beside), 5.0) as f32;
        let before = there(&grains);
        for step in -60..60 {
            let at = |step: i32| Vec2::new(step as f32 * 2.0, 0.0);
            grains.tread(at(step), at(step + 1), radius);
            grains.pass(FRAME, &Level::default());
        }
        settle(&mut grains, &Level::default());
        assert_eq!(grains.lying.count(), count);
        there(&grains) / before
    }

    #[test]
    fn a_body_leaves_a_track_and_a_brute_a_wider_one() {
        let (runner, brute) = (9.0, 24.0);
        assert!(left_by_a_walk(runner, 0.0) < 0.5);
        assert!(left_by_a_walk(brute, 0.0) < 0.5);
        assert!(left_by_a_walk(brute, 13.0) < 0.5);
        assert!(left_by_a_walk(runner, 13.0) > 0.9);
    }

    fn walked_over(app: &mut App, walker: Entity, steps: usize) {
        for _ in 0..steps {
            let mut place = app.world_mut().get_mut::<Transform>(walker).unwrap();
            place.translation.x += 5.0;
            run_frames(app, 1);
        }
    }

    fn over_a_heap(body: impl Bundle) -> (usize, usize) {
        let mut app = playing((move_grains, stir));
        let area = Vec2::new(-60.0, -20.0);
        app.insert_resource(covered(Matter::Earth, 2, area, Vec2::new(120.0, 40.0)));
        let body = app.world_mut().spawn(body).id();
        let in_the_air = |app: &App| app.world().resource::<Grains>().flying.len();
        run_frames(&mut app, 2);
        let standing = in_the_air(&app);
        walked_over(&mut app, body, 1);
        (standing, in_the_air(&app))
    }

    #[test]
    fn whoever_walks_and_whatever_flies_by_stirs_a_heap_and_standing_still_does_not() {
        let still = Enemy {
            speed: 0.0,
            damage: 0.0,
        };
        let (standing, walking) = over_a_heap(enemy_of_kind(Kind::Grunt, still, 1.0, Vec2::ZERO));
        assert_eq!(standing, 0);
        assert!(walking > 0);
        let (standing, flying) = over_a_heap(bolt(1.0, Vec2::ZERO, Vec2::X));
        assert_eq!(standing, 0);
        assert!(flying > 0);
    }

    #[test]
    fn a_shot_raises_only_a_little_of_a_heap_and_nothing_that_lies_flat() {
        for (layers, is_raised) in [(1, false), (2, true)] {
            let area = Vec2::new(-100.0, -20.0);
            let mut grains = covered(Matter::Earth, layers, area, Vec2::new(200.0, 40.0));
            let count = grains.lying.count();
            for step in -10..10 {
                let at = |step: i32| Vec2::new(step as f32 * 8.0, 0.0);
                grains.draw_along(at(step), at(step + 1), 4.0);
            }
            assert_eq!(!grains.flying.is_empty(), is_raised);
            assert!(grains.flying.len() * 10 < count);
        }
    }

    #[test]
    fn a_heap_that_is_dug_into_slides_until_it_holds() {
        let level = Level::default();
        for matter in Matter::ALL {
            let mut grains = Grains::default();
            for _ in 0..3000 {
                let grain = Grain { matter, shade: 0 };
                grains.lying.rest(grain, Vec2::ZERO, Vec2::X, &level);
            }
            for (cell, _) in cells_within(Vec2::new(10.0, 0.0), 10.0) {
                while grains.lying.lift(cell).is_some() {}
            }
            let count = grains.lying.count();
            let steep = grains.lying.cells();
            assert!(
                steep
                    .filter(|it| grains.lying.slide_from(*it, &level).is_some())
                    .count()
                    > 0
            );
            settle(&mut grains, &level);
            assert_eq!(grains.lying.count(), count);
            assert_holds(&grains, &level);
        }
    }

    #[test]
    fn an_ember_that_is_stirred_keeps_its_heat() {
        let mut grains = Grains::default();
        let matter = Matter::Ember;
        let grain = Grain { matter, shade: 0 };
        let cell = grains
            .lying
            .rest(grain, Vec2::ZERO, Vec2::X, &Level::default())
            .unwrap();
        grains.glowing.push(Glowing {
            cell,
            matter,
            heat: 0.5,
        });
        grains.blow_away(&Level::default(), Vec2::ZERO, 20.0);
        assert!(grains.glowing.is_empty());
        assert_eq!(grains.flying[0].heat, 0.5);
    }

    #[test]
    fn stirring_forever_loses_no_grain_and_remembers_no_more_than_lies_there() {
        let level = Level::default();
        let mut grains = covered(Matter::Blood, 1, Vec2::splat(-80.0), Vec2::splat(160.0));
        let count = grains.lying.count();
        for blast in 0..40 {
            let at = Vec2::new((blast % 5) as f32 * 30.0 - 60.0, 0.0);
            grains.blow_away(&level, at, 70.0);
            while !grains.flying.is_empty() {
                grains.pass(FRAME, &level);
            }
        }
        assert_eq!(grains.lying.count(), count);
        assert_eq!(grains.lying.cells().count(), count);
        while grains.lying.count() > 0 {
            grains.lying.remove_oldest();
        }
        assert_eq!(grains.lying.cells().count(), 0);
    }
}
