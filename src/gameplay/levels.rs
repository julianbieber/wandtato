//! What each wave is fought in: opens a new level whenever the fighting starts, with
//! the gold that lies in it and the enemies that guard it, or with the boss.

use bevy::{prelude::*, time::Real};

use super::{
    Phase,
    arena::Level,
    enemy::Asleep,
    gold::{pieces_in_piles, pile_of_gold},
    maze::{Room, WIDEST_BODY},
    player::Player,
    waves::{WAVES, Wave},
};

const FIRST_ROOMS: u32 = 6;
const MORE_ROOMS: u32 = 2;
const FIRST_PILES: u32 = 2;
const WAVES_PER_MORE_PILE: u32 = 3;
const GUARDS_PER_PILE: u32 = 3;
const GUARD_DISTANCE: f32 = 46.0;
const BOSS_STARTS_AT: Vec2 = Vec2::new(480.0, 0.0);

/// Gives every wave a maze of its own with the player in its middle, and the last wave an
/// open room with the boss. Without it the level stays as it is and holds neither gold
/// nor guards nor a boss.
pub fn open_levels(app: &mut App) {
    app.init_resource::<MazeSeed>()
        .add_systems(OnEnter(Phase::Fighting), open_level);
}

/// Decides the mazes of the coming runs. By default every run gets others.
#[derive(Resource, Clone, Copy, Default)]
pub struct MazeSeed(pub Option<u64>);

impl MazeSeed {
    fn of_wave(self, wave: u32, time: &Time<Real>) -> u64 {
        let run = self.0.unwrap_or(time.elapsed().as_nanos() as u64);
        run.wrapping_mul(u64::from(WAVES) + 1)
            .wrapping_add(u64::from(wave))
    }
}

pub fn open_level(
    seed: Res<MazeSeed>,
    time: Res<Time<Real>>,
    mut wave: ResMut<Wave>,
    mut level: ResMut<Level>,
    mut player: Single<&mut Transform, With<Player>>,
    mut commands: Commands,
) {
    let number = wave.number();
    let seed = seed.of_wave(number, &time);
    if number == WAVES {
        *level = Level::for_boss(seed);
        commands.spawn(wave.boss(BOSS_STARTS_AT));
    } else {
        *level = Level::maze(seed, rooms(number));
    }
    player.translation = Vec3::ZERO.with_z(player.translation.z);

    let hoards = hoards(level.rooms(), piles(number));
    let count = hoards.len() as u32;
    for (index, hoard) in (0..).zip(&hoards) {
        let pieces = share(pieces_in_piles(wave.enemies()), count, index);
        for piece in pile_of_gold(hoard.deepest, pieces) {
            commands.spawn(piece);
        }
        for guard in 0..GUARDS_PER_PILE {
            let turn = Rot2::turn_fraction(guard as f32 / GUARDS_PER_PILE as f32);
            let beside = hoard.deepest + turn * Vec2::Y * GUARD_DISTANCE;
            let at = level.walk(hoard.deepest, beside, WIDEST_BODY);
            commands.spawn((wave.next_enemy(at), Asleep));
        }
    }
    wave.spread_arrivals();
}

fn rooms(wave: u32) -> usize {
    (FIRST_ROOMS + MORE_ROOMS * (wave - 1)) as usize
}

fn piles(wave: u32) -> usize {
    (FIRST_PILES + (wave - 1) / WAVES_PER_MORE_PILE) as usize
}

fn share(whole: u32, parts: u32, index: u32) -> u32 {
    whole / parts + u32::from(index < whole % parts)
}

fn hoards(rooms: &[Room], most: usize) -> Vec<Room> {
    let mut away: Vec<Room> = rooms
        .iter()
        .filter(|room| !room.is_start)
        .copied()
        .collect();
    away.sort_by(|a, b| {
        let nearer = a
            .deepest
            .length_squared()
            .total_cmp(&b.deepest.length_squared());
        b.is_dead_end.cmp(&a.is_dead_end).then(nearer)
    });
    away.truncate(most);
    away
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::{
        gameplay::{
            boss::Boss,
            combat::CombatPlugin,
            enemy::{Enemy, Kind},
            gold::{GoldPiece, GoldPlugin},
            hud::HudPlugin,
            player::PlayerPlugin,
            testing::{count, playing, run_frames},
            waves::WavesPlugin,
        },
        screens::Screen,
    };

    fn run() -> App {
        playing((
            CombatPlugin,
            HudPlugin,
            PlayerPlugin,
            GoldPlugin,
            WavesPlugin,
            open_levels,
            |app: &mut App| {
                app.insert_resource(MazeSeed(Some(3)));
            },
        ))
    }

    fn go_to(app: &mut App, phase: Phase) {
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(phase);
        app.update();
    }

    fn next_wave(app: &mut App) {
        go_to(app, Phase::Break);
        go_to(app, Phase::Fighting);
    }

    fn deepest(app: &App) -> Vec<Room> {
        app.world().resource::<Level>().rooms().to_vec()
    }

    fn places<C: Component>(app: &mut App) -> Vec<Vec2> {
        app.world_mut()
            .query_filtered::<&Transform, With<C>>()
            .iter(app.world())
            .map(|at| at.translation.truncate())
            .collect()
    }

    #[test]
    fn every_wave_before_the_last_has_more_rooms_than_the_one_before() {
        let mut app = run();
        let mut before = deepest(&app).len();
        for _ in 2..WAVES {
            next_wave(&mut app);
            let now = deepest(&app).len();
            assert!(now > before, "{now} after {before}");
            before = now;
        }
    }

    #[test]
    fn only_the_last_wave_has_a_boss_and_it_has_one_open_room_without_gold_or_guards() {
        let mut app = run();
        for _ in 1..WAVES {
            assert_eq!(count::<Boss>(&mut app), 0);
            next_wave(&mut app);
        }
        assert_eq!(places::<Boss>(&mut app), [BOSS_STARTS_AT]);
        assert_eq!(count::<GoldPiece>(&mut app), 0);
        assert_eq!(count::<Asleep>(&mut app), 0);
        let level = app.world().resource::<Level>();
        assert_eq!(level.rooms().len(), 1);
        assert!(level.obstacles().is_empty());
        assert!(level.has_room(BOSS_STARTS_AT, Kind::Boss.traits().radius));
    }

    #[test]
    fn a_restarted_run_is_back_in_a_level_of_few_rooms() {
        let mut app = run();
        let first = deepest(&app).len();
        next_wave(&mut app);
        go_to(&mut app, Phase::Lost);
        app.world_mut()
            .resource_mut::<NextState<Screen>>()
            .set(Screen::Gameplay);
        go_to(&mut app, Phase::Fighting);
        assert_eq!(deepest(&app).len(), first);
    }

    #[test]
    fn a_wave_starts_with_the_player_in_the_middle() {
        let mut app = run();
        let mut players = app
            .world_mut()
            .query_filtered::<&mut Transform, With<Player>>();
        let mut player = players.single_mut(app.world_mut()).unwrap();
        player.translation = Vec3::new(400.0, 300.0, 0.0);
        next_wave(&mut app);
        assert_eq!(places::<Player>(&mut app), [Vec2::ZERO]);
    }

    #[test]
    fn two_piles_of_the_first_wave_lie_at_the_end_of_dead_ends_with_guards_near_them() {
        for seed in 0..20 {
            let level = Level::maze(seed, rooms(1));
            let hoards = hoards(level.rooms(), piles(1));
            assert_eq!(hoards.len(), 2, "seed {seed}");
            assert!(hoards.iter().all(|room| room.is_dead_end && !room.is_start));
        }
        let mut app = run();
        let hoards = hoards(&deepest(&app), piles(1));
        for at in places::<GoldPiece>(&mut app) {
            assert!(hoards.iter().any(|room| room.deepest.distance(at) < 40.0));
        }
        let guards = places::<Asleep>(&mut app);
        assert_eq!(guards.len(), 6);
        for at in guards {
            assert!(hoards.iter().any(|room| room.deepest.distance(at) < 60.0));
        }
    }

    #[test]
    fn most_piles_of_every_wave_lie_in_dead_ends() {
        for wave in 1..WAVES {
            for seed in 0..10 {
                let level = Level::maze(seed, rooms(wave));
                let hoards = hoards(level.rooms(), piles(wave));
                let ends = hoards.iter().filter(|room| room.is_dead_end).count();
                assert_eq!(hoards.len(), piles(wave));
                assert!(2 * ends > hoards.len(), "wave {wave}, seed {seed}");
            }
        }
    }

    #[test]
    fn guards_are_part_of_the_enemies_of_their_wave() {
        let mut app = run();
        let expected = app.world().resource::<Wave>().enemies() as usize;
        let mut met: HashSet<Entity> = HashSet::new();
        while *app.world().resource::<State<Phase>>() == Phase::Fighting {
            let mut enemies = app.world_mut().query_filtered::<Entity, With<Enemy>>();
            met.extend(enemies.iter(app.world()));
            app.update();
        }
        assert!(
            met.len().abs_diff(expected) <= 1,
            "{} of {expected}",
            met.len()
        );
    }

    #[test]
    fn the_gold_of_a_wave_is_gone_with_it() {
        let mut app = run();
        run_frames(&mut app, 2);
        let laid = count::<GoldPiece>(&mut app);
        assert!(laid > 0);
        go_to(&mut app, Phase::Break);
        assert_eq!(count::<GoldPiece>(&mut app), 0);
    }
}
