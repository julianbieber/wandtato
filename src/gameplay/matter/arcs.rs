//! How lightning looks while it runs through water.

use bevy::{platform::collections::HashMap, prelude::*};

use super::{
    lying::{CELL, WIDEST_GAP, cells_within, centre_of},
    shock::Shocked,
};
use crate::gameplay::{Phase, Step, light::Light};

const LASTS: f32 = 0.35;
const REACHES_ALL_AFTER: f32 = 0.1;
const CELLS_PER_STRAND: usize = 200;
const MOST_STRANDS: usize = 24;
const STEP: f32 = 1.5 * WIDEST_GAP as f32 * CELL;
const STEPS_PER_BEND: usize = 3;
const BEND: f32 = 6.0;
const BENDS_PER_SECOND: f32 = 22.0;
const LEAST_LIT: usize = 40;
const GLOW: LinearRgba = LinearRgba::rgb(5.0, 4.8, 2.6);
const GLOW_BEYOND: f32 = 130.0;

pub fn strike_arcs(app: &mut App) {
    app.add_observer(show_shock)
        .add_systems(Update, fade.in_set(Step::Move));
}

/// Lightning in one puddle, as strands that fork from where it struck.
#[derive(Component)]
pub struct Arcs {
    strands: Vec<Vec<Vec2>>,
    longest: usize,
    age: f32,
}

impl Arcs {
    /// The pieces of every strand as far as it has come, from end to end.
    pub fn pieces(&self) -> impl Iterator<Item = (Vec2, Vec2)> {
        let reached = self.longest as f32 * self.age / REACHES_ALL_AFTER;
        let beat = (self.age * BENDS_PER_SECOND) as u32;
        self.strands.iter().flat_map(move |strand| {
            let shown = strand.len().min(reached as usize + 2);
            let bent = move |index: usize| {
                let at = strand[index];
                if index == 0 { at } else { at + bend(at, beat) }
            };
            (1..shown).map(move |index| (bent(index - 1), bent(index)))
        })
    }

    /// How bright it still is, from one to zero.
    pub fn strength(&self) -> f32 {
        (1.0 - self.age / LASTS).clamp(0.0, 1.0)
    }
}

fn bend(at: Vec2, beat: u32) -> Vec2 {
    let mixed = (at + 17.0 * beat as f32).dot(Vec2::new(12.9898, 78.233));
    let mixed = (mixed.sin() * 43758.547).fract();
    Vec2::from_angle(mixed * 40.0) * BEND * mixed.abs().sqrt()
}

fn show_shock(shocked: On<Shocked>, mut commands: Commands) {
    let puddle = &shocked.puddle;
    let Some((start, _)) = puddle.first() else {
        return;
    };
    let start = centre_of(*start);
    let strands = strands(puddle, start);
    let reach = puddle
        .iter()
        .map(|(cell, _)| centre_of(*cell).distance(start))
        .fold(0.0, f32::max);
    let mut arcs = commands.spawn((
        DespawnOnExit(Phase::Fighting),
        Transform::from_translation(start.extend(0.0)),
        Arcs {
            longest: strands.iter().map(Vec::len).max().unwrap_or_default(),
            strands,
            age: 0.0,
        },
    ));
    if puddle.len() >= LEAST_LIT {
        arcs.insert(Light::steady(GLOW, reach + GLOW_BEYOND));
    }
}

fn strands(puddle: &[(IVec2, usize)], start: Vec2) -> Vec<Vec<Vec2>> {
    let steps_to: HashMap<IVec2, usize> = puddle.iter().copied().collect();
    let nearer = |cell: IVec2, steps: usize| {
        cells_within(centre_of(cell), STEP)
            .map(|(near, _)| near)
            .filter(|near| steps_to.get(near).is_some_and(|it| *it < steps))
            .min_by(|a, b| {
                let [a, b] = [a, b].map(|it| centre_of(*it).distance_squared(start));
                a.total_cmp(&b)
            })
    };
    let count = (puddle.len() / CELLS_PER_STRAND).clamp(1, MOST_STRANDS);
    (1..=count)
        .map(|strand| {
            let (mut cell, _) = puddle[strand * puddle.len() / count - 1];
            let mut way = vec![cell];
            while let Some(before) = nearer(cell, steps_to[&cell]) {
                cell = before;
                way.push(cell);
            }
            way.reverse();
            way.into_iter()
                .step_by(STEPS_PER_BEND)
                .map(centre_of)
                .collect()
        })
        .collect()
}

fn fade(
    time: Res<Time>,
    mut arcs: Query<(Entity, &mut Arcs, Option<&mut Light>)>,
    mut commands: Commands,
) {
    for (entity, mut arcs, light) in &mut arcs {
        arcs.age += time.delta_secs();
        if let Some(mut light) = light {
            light.color = GLOW * arcs.strength();
        }
        if arcs.age >= LASTS {
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::testing::{count, playing, run_frames};

    fn row(length: i32) -> Vec<(IVec2, usize)> {
        (0..length)
            .map(|x| (IVec2::new(x, 0), (x as usize).div_ceil(2)))
            .collect()
    }

    #[test]
    fn strands_start_where_it_struck_and_one_reaches_the_farthest_water() {
        let strands = strands(&row(400), centre_of(IVec2::ZERO));
        assert!(strands.len() > 1);
        for strand in &strands {
            assert_eq!(strand[0], centre_of(IVec2::ZERO));
        }
        let farthest = strands.iter().flatten().map(|at| at.x).fold(0.0, f32::max);
        assert!(farthest > 780.0, "{farthest}");
    }

    #[test]
    fn a_shock_is_seen_at_once_runs_outward_and_is_soon_gone() {
        let mut app = playing(strike_arcs);
        app.world_mut().trigger(Shocked { puddle: row(400) });
        app.world_mut().flush();
        let pieces = |app: &mut App| {
            let mut arcs = app.world_mut().query::<&Arcs>();
            arcs.iter(app.world()).flat_map(Arcs::pieces).count()
        };
        let at_first = pieces(&mut app);
        assert!(at_first > 0);
        run_frames(&mut app, 1);
        assert!(pieces(&mut app) > 5 * at_first);
        run_frames(&mut app, 4);
        assert_eq!(count::<Arcs>(&mut app), 0);
        assert_eq!(count::<Light>(&mut app), 0);
    }
}
