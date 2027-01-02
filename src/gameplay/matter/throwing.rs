//! What in a fight tears matter loose, and how it flies from there.

use bevy::prelude::*;

use super::{Grains, Matter, Throw};
use crate::gameplay::{
    Phase,
    arena::Level,
    bolt::Bolt,
    combat::{Hit, Killed, Radius, touching},
    enemy::{Enemy, Kind},
    player::Player,
    projectile::{Explosion, Projectile},
};

const BLOOD_PER_DAMAGE: f32 = 3.0;
const MOST_BLOOD_OF_A_HIT: f32 = 120.0;
const BLOOD_PER_AREA: f32 = 1.4;
const SLIME_PER_AREA: f32 = 2.6;
const SLIME_OF_A_BOLT: usize = 45;
const EARTH_PER_BLAST: f32 = 15.0;
const EMBERS_PER_BLAST: f32 = 1.8;
const ASH_PER_BLAST: f32 = 6.0;
const CHIPS_PER_BLAST: f32 = 1.6;
const CHIPS_OF_A_SHOT: usize = 14;

pub fn listen(app: &mut App) {
    app.add_observer(bleed)
        .add_observer(burst)
        .add_observer(blow_up)
        .add_observer(chip_edge.run_if(in_state(Phase::Fighting)))
        .add_observer(spill.run_if(in_state(Phase::Fighting)));
}

type Shots<'w, 's> = Query<'w, 's, (&'static Transform, &'static Radius), With<Projectile>>;
type Blasts<'w, 's> = Query<'w, 's, (&'static Transform, &'static Explosion)>;

fn bleed(
    hit: On<Hit>,
    bodies: Query<(&Transform, &Radius, Has<Player>)>,
    enemies: Query<(&Transform, &Radius), With<Enemy>>,
    bolts: Query<(&Transform, &Radius), With<Bolt>>,
    shots: Shots,
    blasts: Blasts,
    level: Res<Level>,
    mut grains: ResMut<Grains>,
) {
    let Ok((at, radius, is_player)) = bodies.get(hit.entity) else {
        return;
    };
    let push = if is_player {
        away_from(bolts.iter(), at, *radius).or_else(|| away_from(enemies.iter(), at, *radius))
    } else {
        push_of_shot(&shots, &blasts, at, *radius)
    };
    let push = push.unwrap_or_default();
    grains.throw(
        &level,
        Throw {
            matter: Matter::Blood,
            count: (hit.damage * BLOOD_PER_DAMAGE).min(MOST_BLOOD_OF_A_HIT) as usize,
            from: at.translation.truncate() + push * radius.0 * 0.6,
            within: radius.0 * 0.4,
            push: push * 330.0,
            outward: 0.0,
            scatter: 75.0,
            rise: 95.0,
        },
    );
}

fn burst(
    killed: On<Killed>,
    enemies: Query<(&Transform, &Radius, Option<&Kind>), With<Enemy>>,
    shots: Shots,
    blasts: Blasts,
    level: Res<Level>,
    mut grains: ResMut<Grains>,
) {
    let Ok((at, radius, kind)) = enemies.get(killed.entity) else {
        return;
    };
    let (matter, per_area) = match kind {
        Some(Kind::Spitter) => (Matter::Slime, SLIME_PER_AREA),
        _ => (Matter::Blood, BLOOD_PER_AREA),
    };
    let push = push_of_shot(&shots, &blasts, at, *radius).unwrap_or_default();
    grains.throw(
        &level,
        Throw {
            matter,
            count: (radius.0 * radius.0 * per_area) as usize,
            from: at.translation.truncate(),
            within: radius.0 * 0.8,
            push: push * 210.0,
            outward: 90.0,
            scatter: 80.0,
            rise: 130.0,
        },
    );
}

fn blow_up(
    added: On<Add<Explosion>>,
    explosions: Query<(&Transform, &Explosion)>,
    level: Res<Level>,
    mut grains: ResMut<Grains>,
) {
    let Ok((at, explosion)) = explosions.get(added.entity) else {
        return;
    };
    let blast = explosion.blast;
    grains.boil_in_a_blast(&level, at.translation.truncate(), blast);
    for (matter, per_blast, outward, rise) in [
        (Matter::Earth, EARTH_PER_BLAST, 3.9, 170.0),
        (Matter::Chip, CHIPS_PER_BLAST, 6.0, 190.0),
        (Matter::Ash, ASH_PER_BLAST, 1.7, 40.0),
        (Matter::Ember, EMBERS_PER_BLAST, 3.4, 150.0),
    ] {
        grains.throw(
            &level,
            Throw {
                matter,
                count: (blast * per_blast) as usize,
                from: at.translation.truncate(),
                within: blast * 0.45,
                push: Vec2::ZERO,
                outward: blast * outward,
                scatter: blast * 0.5,
                rise,
            },
        );
    }
    let blown_away = grains.flying.len();
    grains.blow_away(&level, at.translation.truncate(), blast);
    grains.catch_in_a_blast(blown_away);
}

fn spill(
    ended: On<Remove<Bolt>>,
    bolts: Query<(&Transform, &Bolt)>,
    level: Res<Level>,
    mut grains: ResMut<Grains>,
) {
    let Ok((at, bolt)) = bolts.get(ended.entity) else {
        return;
    };
    grains.throw(
        &level,
        Throw {
            matter: Matter::Slime,
            count: SLIME_OF_A_BOLT,
            from: at.translation.truncate(),
            within: 8.0,
            push: bolt.velocity * 0.3,
            outward: 30.0,
            scatter: 40.0,
            rise: 50.0,
        },
    );
}

fn chip_edge(
    ended: On<Remove<(Projectile, Bolt)>>,
    shots: Query<(&Transform, Option<&Projectile>)>,
    level: Res<Level>,
    mut grains: ResMut<Grains>,
) {
    let Ok((at, projectile)) = shots.get(ended.entity) else {
        return;
    };
    if projectile.is_some_and(|it| it.shot().gust > 0.0) {
        return;
    }
    let at = at.translation.truncate();
    let edge = level.clamp(at, 0.0);
    let Some(back) = (edge - at).try_normalize() else {
        return;
    };
    grains.throw(
        &level,
        Throw {
            matter: Matter::Chip,
            count: CHIPS_OF_A_SHOT,
            from: edge,
            within: 3.0,
            push: back * 210.0,
            outward: 0.0,
            scatter: 110.0,
            rise: 110.0,
        },
    );
}

fn push_of_shot(shots: &Shots, blasts: &Blasts, body: &Transform, radius: Radius) -> Option<Vec2> {
    let blasts = blasts.iter().map(|(at, blast)| (at, Radius(blast.blast)));
    away_from(shots.iter().map(|(at, size)| (at, *size)), body, radius)
        .or_else(|| away_from(blasts, body, radius))
}

fn away_from<'a, R: std::borrow::Borrow<Radius>>(
    sources: impl Iterator<Item = (&'a Transform, R)>,
    body: &Transform,
    radius: Radius,
) -> Option<Vec2> {
    sources
        .filter(|(at, size)| touching(at, *size.borrow(), body, radius))
        .map(|(at, _)| (body.translation - at.translation).truncate())
        .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
        .and_then(Vec2::try_normalize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        bolt::{BoltPlugin, bolt},
        matter::move_grains,
        player::PlayerPlugin,
        projectile::{ProjectilePlugin, release},
        spell::{Spell, next_cast},
        testing::{count, playing, run_frames},
    };
    use crate::screens::Screen;

    const AT: Vec2 = Vec2::new(300.0, 100.0);
    const OUTSIDE: Vec2 = Vec2::new(1e5, 0.0);

    fn fight_with_shots_in_flight() -> App {
        let mut app = playing((
            PlayerPlugin,
            BoltPlugin,
            ProjectilePlugin,
            move_grains,
            listen,
        ));
        app.world_mut().spawn(bolt(1.0, AT, 2.0 * AT));
        app.world_mut().spawn(bolt(1.0, OUTSIDE, 2.0 * OUTSIDE));
        let cast = next_cast(&[Some(Spell::Spark)], 0).unwrap();
        release(
            cast.shots,
            OUTSIDE,
            Vec2::X,
            &Level::default(),
            &mut app.world_mut().commands(),
        );
        app.world_mut().flush();
        assert_eq!(count::<Bolt>(&mut app), 2);
        assert!(count::<Projectile>(&mut app) > 0);
        app
    }

    fn assert_nothing_is_left(app: &mut App) {
        run_frames(app, 1);
        assert_eq!(count::<Bolt>(app) + count::<Projectile>(app), 0);
        let grains = app.world().resource::<Grains>();
        assert_eq!(grains.flying.len(), 0);
        assert_eq!(grains.lying.count(), 0);
    }

    #[test]
    fn what_is_in_flight_when_the_fight_ends_leaves_nothing() {
        for end in [Phase::Break, Phase::Won, Phase::Lost] {
            let mut app = fight_with_shots_in_flight();
            app.world_mut().resource_mut::<NextState<Phase>>().set(end);
            assert_nothing_is_left(&mut app);
        }
    }

    #[test]
    fn what_is_in_flight_when_the_run_is_left_leaves_nothing() {
        let mut app = fight_with_shots_in_flight();
        app.world_mut()
            .resource_mut::<NextState<Screen>>()
            .set(Screen::Main);
        assert_nothing_is_left(&mut app);
    }
}
