//! The waves of a run: how long they last, how hard they are, and when, where and as
//! which kind their enemies arrive. Enemies with too long a way to the player arrive
//! again nearby.

use std::time::Duration;

use bevy::prelude::*;

use super::{
    Phase, Step,
    arena::Level,
    boss::{Boss, boss},
    camera::battlefield,
    combat::Health,
    debug_start::DebugStart,
    enemy::{Asleep, Enemy, Kind, WalkedFrom, enemy_of_kind},
    hud::WaveReadout,
    maze::WIDEST_BODY,
    player::Player,
    ways::{Ways, find_ways, keep_ways},
};
use crate::screens::Screen;

pub const WAVES: u32 = 10;
const WAVE_LENGTH: Duration = Duration::from_secs(30);
const MOST_ATTEMPTS: u32 = 64;
const LONGEST_DETOUR: f32 = 560.0;
const LEFT_BEHIND: f32 = 1700.0;
const FAR_OUT_OF_SIGHT: f32 = 120.0;
const FIRST_WAVE_WITH_RUNNERS: u32 = 3;
const FIRST_WAVE_WITH_SPITTERS: u32 = 4;
const FIRST_WAVE_WITH_BRUTES: u32 = 5;

pub struct WavesPlugin;

impl Plugin for WavesPlugin {
    fn build(&self, app: &mut App) {
        keep_ways(app);
        app.init_resource::<DebugStart>()
            .add_systems(OnEnter(Screen::Gameplay), start_first_wave)
            .add_systems(OnEnter(Phase::Break), restore_health)
            .add_systems(OnExit(Phase::Break), advance_wave)
            .add_systems(
                Update,
                (
                    (return_stragglers, send_enemies, count_down)
                        .chain()
                        .after(find_ways)
                        .in_set(Step::Move),
                    update_wave_readout.run_if(in_state(Screen::Gameplay)),
                ),
            );
    }
}

/// The wave that is fought, or was fought last during a break.
#[derive(Resource)]
pub struct Wave {
    number: u32,
    countdown: Timer,
    arrivals: Timer,
    sent: u32,
    returned: u32,
}

impl Wave {
    fn new(number: u32) -> Self {
        let interval = WAVE_LENGTH / difficulty(number).enemies;
        Self {
            number,
            countdown: Timer::new(WAVE_LENGTH, TimerMode::Once),
            arrivals: Timer::new(interval, TimerMode::Repeating),
            sent: 0,
            returned: 0,
        }
    }

    /// Counted from 1.
    pub fn number(&self) -> u32 {
        self.number
    }

    /// How many enemies it brings in all.
    pub fn enemies(&self) -> u32 {
        difficulty(self.number).enemies
    }

    /// The next of its enemies, complete to spawn at `position`. Counts it as arrived.
    pub fn next_enemy(&mut self, position: Vec2) -> impl Bundle + use<> {
        let Difficulty {
            grunt_health,
            grunt,
            ..
        } = difficulty(self.number);
        let kind = arrival_kind(self.number, self.sent);
        self.sent += 1;
        enemy_of_kind(kind, grunt, grunt_health, position)
    }

    /// A boss as strong as this wave makes him, complete to spawn at `position`. He is not
    /// one of its [`Wave::enemies`].
    pub fn boss(&self, position: Vec2) -> impl Bundle + use<> {
        let Difficulty {
            grunt_health,
            grunt,
            ..
        } = difficulty(self.number);
        boss(grunt, grunt_health, position)
    }

    /// Lets the enemies that have not arrived yet do so evenly over the whole wave.
    pub fn spread_arrivals(&mut self) {
        let left = self.enemies().saturating_sub(self.sent).max(1);
        self.arrivals = Timer::new(WAVE_LENGTH / left, TimerMode::Repeating);
    }
}

struct Difficulty {
    enemies: u32,
    grunt_health: f32,
    grunt: Enemy,
}

fn difficulty(wave: u32) -> Difficulty {
    let harder = wave - 1;
    let growth = harder as f32;
    Difficulty {
        enemies: 33 + 5 * harder,
        grunt_health: 20.0 + 5.0 * growth,
        grunt: Enemy {
            speed: 90.0 + 5.0 * growth,
            damage: 10.0 + growth,
        },
    }
}

fn start_first_wave(start: Res<DebugStart>, mut commands: Commands) {
    commands.insert_resource(Wave::new(start.wave));
}

fn advance_wave(mut wave: ResMut<Wave>) {
    *wave = Wave::new(wave.number + 1);
}

fn restore_health(mut health: Single<&mut Health, With<Player>>) {
    **health = Health::full(health.max);
}

fn send_enemies(
    time: Res<Time>,
    player: Single<&Transform, With<Player>>,
    level: Res<Level>,
    ways: Res<Ways>,
    mut wave: ResMut<Wave>,
    mut commands: Commands,
) {
    wave.arrivals.tick(time.delta());
    for _ in 0..wave.arrivals.times_finished_this_tick() {
        let position = arrival_point(wave.sent, player.translation.truncate(), &level, &ways);
        commands.spawn(wave.next_enemy(position));
    }
}

fn return_stragglers(
    player: Single<&Transform, (With<Player>, Without<Enemy>)>,
    level: Res<Level>,
    ways: Res<Ways>,
    mut enemies: Query<
        (&mut Transform, &mut WalkedFrom),
        (With<Enemy>, Without<Asleep>, Without<Boss>),
    >,
    mut wave: ResMut<Wave>,
) {
    let player = player.translation.truncate();
    let near = battlefield(player).inflate(FAR_OUT_OF_SIGHT);
    for (mut enemy, mut walked_from) in &mut enemies {
        let at = enemy.translation.truncate();
        let is_behind = || {
            ways.length(&level, at)
                .is_none_or(|length| length > LEFT_BEHIND)
        };
        if !near.contains(at) && is_behind() {
            let position = arrival_point(wave.returned, player, &level, &ways);
            wave.returned += 1;
            enemy.translation = position.extend(enemy.translation.z);
            walked_from.0 = position;
        }
    }
}

fn count_down(time: Res<Time>, mut wave: ResMut<Wave>, mut next: ResMut<NextState<Phase>>) {
    if wave.countdown.tick(time.delta()).just_finished() {
        next.set(if wave.number < WAVES {
            Phase::Break
        } else {
            Phase::Won
        });
    }
}

fn update_wave_readout(wave: Res<Wave>, mut readout: Single<&mut Text, With<WaveReadout>>) {
    let seconds = wave.countdown.remaining_secs().ceil();
    readout.set_if_neq(Text(format!(
        "Wave {}/{WAVES}   {seconds:.0} s",
        wave.number
    )));
}

fn arrival_kind(wave: u32, index: u32) -> Kind {
    if wave >= FIRST_WAVE_WITH_BRUTES && index % 12 == 6 {
        Kind::Brute
    } else if wave >= FIRST_WAVE_WITH_RUNNERS && index % 3 == 2 {
        Kind::Runner
    } else if wave >= FIRST_WAVE_WITH_SPITTERS && index % 6 == 3 {
        Kind::Spitter
    } else {
        Kind::Grunt
    }
}

fn arrival_point(index: u32, player: Vec2, level: &Level, ways: &Ways) -> Vec2 {
    const GOLDEN: f32 = 0.618_034;
    const ANOTHER: f32 = 0.414_214;
    let battlefield = battlefield(player);
    let place = |attempt: u32| {
        let along = index as f32 * GOLDEN + attempt as f32 * ANOTHER;
        edge_point(battlefield, along.fract())
    };
    let mut nearest = (f32::MAX, None);
    for point in (0..MOST_ATTEMPTS).map(place) {
        if !level.has_room(point, WIDEST_BODY) {
            continue;
        }
        let Some(length) = ways.length(level, point) else {
            continue;
        };
        let detour = length - point.distance(player);
        if detour <= LONGEST_DETOUR {
            return point;
        }
        if detour < nearest.0 {
            nearest = (detour, Some(point));
        }
    }
    nearest
        .1
        .unwrap_or_else(|| level.clamp(place(0), WIDEST_BODY))
}

fn edge_point(area: Rect, fraction: f32) -> Vec2 {
    let Vec2 { x: w, y: h } = area.size();
    let along = fraction * 2.0 * (w + h);
    if along < w {
        Vec2::new(area.min.x + along, area.max.y)
    } else if along < w + h {
        Vec2::new(area.max.x, area.max.y - (along - w))
    } else if along < 2.0 * w + h {
        Vec2::new(area.max.x - (along - w - h), area.min.y)
    } else {
        Vec2::new(area.min.x, area.min.y + (along - 2.0 * w - h))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        Pause,
        arena::frame,
        camera::{LARGEST_PICTURE, PICTURE},
        combat::{CombatPlugin, Hit},
        enemy::EnemyPlugin,
        hud::HudPlugin,
        limit_frame_length,
        player::PlayerPlugin,
        projectile::{Projectile, ProjectilePlugin, projectile, release},
        spell::{Spell, next_cast},
        testing::{FRAME, count, playing, run_frames},
    };

    fn run() -> App {
        playing((CombatPlugin, HudPlugin, PlayerPlugin, WavesPlugin))
    }

    fn enter(app: &mut App, phase: Phase) {
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(phase);
        app.update();
    }

    fn phase(app: &App) -> Phase {
        *app.world().resource::<State<Phase>>().get()
    }

    fn wave(app: &App) -> &Wave {
        app.world().resource::<Wave>()
    }

    fn nearly_end_wave(app: &mut App) {
        let almost = WAVE_LENGTH - Duration::from_secs_f32(FRAME / 2.0);
        app.world_mut()
            .resource_mut::<Wave>()
            .countdown
            .set_elapsed(almost);
    }

    fn end_wave(app: &mut App) {
        nearly_end_wave(app);
        run_frames(app, 2);
    }

    fn player_health(app: &mut App) -> Mut<'_, Health> {
        app.world_mut()
            .query_filtered::<&mut Health, With<Player>>()
            .single_mut(app.world_mut())
            .unwrap()
    }

    fn readout(app: &mut App) -> String {
        app.world_mut()
            .query_filtered::<&Text, With<WaveReadout>>()
            .single(app.world())
            .unwrap()
            .0
            .clone()
    }

    #[test]
    fn every_wave_brings_more_and_tougher_enemies() {
        for number in 1..WAVES {
            let (now, next) = (difficulty(number), difficulty(number + 1));
            assert!(next.enemies > now.enemies);
            assert!(next.grunt_health > now.grunt_health);
            assert!(next.grunt.speed > now.grunt.speed);
            assert!(next.grunt.damage > now.grunt.damage);
        }
    }

    fn kinds(wave: u32) -> Vec<Kind> {
        (0..difficulty(wave).enemies)
            .map(|index| arrival_kind(wave, index))
            .collect()
    }

    #[test]
    fn runners_join_the_grunts_in_wave_three_spitters_in_four_and_brutes_in_five() {
        for number in 1..=WAVES {
            let kinds = kinds(number);
            assert!(kinds.contains(&Kind::Grunt));
            assert_eq!(kinds.contains(&Kind::Runner), number >= 3, "wave {number}");
            assert_eq!(kinds.contains(&Kind::Spitter), number >= 4, "wave {number}");
            assert_eq!(kinds.contains(&Kind::Brute), number >= 5, "wave {number}");
        }
    }

    #[test]
    fn the_mix_keeps_a_waves_total_health_within_a_fifth_of_grunts_alone() {
        for number in 1..=WAVES {
            let kinds = kinds(number);
            let mixed: f32 = kinds.iter().map(|kind| kind.traits().health).sum();
            let share = mixed / kinds.len() as f32;
            assert!((0.8..=1.2).contains(&share), "wave {number}: {share}");
        }
    }

    #[test]
    fn the_player_outruns_every_enemy_in_every_wave() {
        let mut app = run();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyD);
        run_frames(&mut app, 1);
        let player_speed = app
            .world_mut()
            .query_filtered::<&Transform, With<Player>>()
            .single(app.world())
            .unwrap()
            .translation
            .x
            / FRAME;
        for number in 1..=WAVES {
            for kind in kinds(number) {
                let speed = difficulty(number).grunt.speed * kind.traits().speed;
                assert!(speed < player_speed, "{kind:?} in wave {number}: {speed}");
            }
        }
    }

    #[test]
    fn arrivals_have_the_health_of_their_kind() {
        let mut app = run();
        app.insert_resource(Wave::new(5));
        run_frames(&mut app, 60);
        let sent = wave(&app).sent;
        assert!(sent > 6);
        let mut arrived: Vec<f32> = app
            .world_mut()
            .query_filtered::<&Health, With<Enemy>>()
            .iter(app.world())
            .map(|health| health.max)
            .collect();
        let mut expected: Vec<f32> = (0..sent)
            .map(|index| arrival_kind(5, index).traits().health * difficulty(5).grunt_health)
            .collect();
        arrived.sort_by(f32::total_cmp);
        expected.sort_by(f32::total_cmp);
        assert_eq!(arrived, expected);
    }

    #[test]
    fn enemies_keep_arriving() {
        let mut app = run();
        let interval = wave(&app).arrivals.duration().as_secs_f32();
        run_frames(&mut app, (3.0 * interval / FRAME).ceil() as usize + 1);
        assert_eq!(count::<Enemy>(&mut app), 3);
    }

    #[test]
    fn an_enemy_left_far_behind_arrives_again_near_the_player_with_the_health_it_had() {
        let mut app = run();
        let grunt = difficulty(1).grunt;
        let [near, far] = [600.0, 1760.0].map(|x| {
            let enemy = enemy_of_kind(Kind::Grunt, grunt, 7.0, Vec2::new(x, 0.0));
            app.world_mut().spawn(enemy).id()
        });
        run_frames(&mut app, 1);
        let at = |entity| {
            let transform = app.world().get::<Transform>(entity).unwrap();
            transform.translation.truncate()
        };
        assert_eq!(at(near), Vec2::new(600.0, 0.0));
        assert_eq!(at(far), arrival(0, Vec2::ZERO));
        let health = app.world().get::<Health>(far).unwrap();
        assert_eq!(*health, Health::full(7.0));
    }

    #[test]
    fn a_spark_hits_a_runner_of_the_last_wave_at_a_low_frame_rate() {
        let Difficulty {
            grunt,
            grunt_health,
            ..
        } = difficulty(WAVES);
        let missed: Vec<u32> = (100..200)
            .filter(|&distance| {
                let mut app = playing((
                    CombatPlugin,
                    PlayerPlugin,
                    EnemyPlugin,
                    ProjectilePlugin,
                    limit_frame_length,
                ));
                let at = Vec2::new(distance as f32, 0.0);
                let runner = enemy_of_kind(Kind::Runner, grunt, grunt_health, at);
                let runner = app.world_mut().spawn(runner).id();
                let cast = next_cast(&[Some(Spell::Spark)], 0).unwrap();
                let mut commands = app.world_mut().commands();
                release(
                    cast.shots,
                    Vec2::ZERO,
                    Vec2::X,
                    &Level::default(),
                    &mut commands,
                );
                run_frames(&mut app, 10);
                let health = app.world().get::<Health>(runner).unwrap();
                health.current == health.max
            })
            .collect();
        assert!(missed.is_empty(), "missed at {missed:?}");
    }

    #[test]
    fn a_shot_does_not_hit_an_enemy_between_where_it_was_left_and_where_it_arrives() {
        let mut app = playing((
            CombatPlugin,
            HudPlugin,
            PlayerPlugin,
            ProjectilePlugin,
            WavesPlugin,
        ));
        let left = Vec2::new(0.0, -1500.0);
        let arrives = arrival(0, Vec2::ZERO);
        let straggler = enemy_of_kind(Kind::Grunt, difficulty(1).grunt, 7.0, left);
        let straggler = app.world_mut().spawn(straggler).id();
        let shot = next_cast(&[Some(Spell::Spark)], 0).unwrap().shots.remove(0);
        let between = left.lerp(arrives, 0.5);
        app.world_mut()
            .spawn(projectile(Projectile::new(shot, Vec2::ZERO), between));
        run_frames(&mut app, 1);
        let at = app.world().get::<Transform>(straggler).unwrap().translation;
        assert_eq!(at.truncate(), arrives);
        let health = app.world().get::<Health>(straggler).unwrap();
        assert_eq!(*health, Health::full(7.0));
    }

    #[test]
    fn a_wave_lasts_its_full_length() {
        let mut app = run();
        let frames = (WAVE_LENGTH.as_secs_f32() / FRAME) as usize;
        run_frames(&mut app, frames - 2);
        assert_eq!(phase(&app), Phase::Fighting);
        run_frames(&mut app, 4);
        assert_eq!(phase(&app), Phase::Break);
    }

    #[test]
    fn the_end_of_a_wave_clears_the_arena_but_keeps_the_player_and_heals_them() {
        let mut app = run();
        run_frames(&mut app, 20);
        let shot = next_cast(&[Some(Spell::Spark)], 0).unwrap().shots.remove(0);
        app.world_mut()
            .spawn(projectile(Projectile::new(shot, Vec2::X), Vec2::ZERO));
        player_health(&mut app).current = 1.0;
        assert!(count::<Enemy>(&mut app) > 0);
        end_wave(&mut app);
        assert_eq!(phase(&app), Phase::Break);
        assert_eq!(count::<Enemy>(&mut app), 0);
        assert_eq!(count::<Projectile>(&mut app), 0);
        let health = *player_health(&mut app);
        assert_eq!(health, Health::full(health.max));
    }

    #[test]
    fn the_wave_after_a_break_is_the_next_one_with_a_full_countdown() {
        let mut app = run();
        end_wave(&mut app);
        enter(&mut app, Phase::Fighting);
        assert_eq!(readout(&mut app), "Wave 2/10   30 s");
        run_frames(&mut app, 11);
        let health = app
            .world_mut()
            .query_filtered::<&Health, With<Enemy>>()
            .iter(app.world())
            .next()
            .unwrap();
        assert_eq!(health.max, difficulty(2).grunt_health);
    }

    #[test]
    fn surviving_the_last_wave_wins_the_run() {
        let mut app = run();
        for number in 1..WAVES {
            assert_eq!(wave(&app).number, number);
            end_wave(&mut app);
            assert_eq!(phase(&app), Phase::Break);
            enter(&mut app, Phase::Fighting);
        }
        end_wave(&mut app);
        assert_eq!(phase(&app), Phase::Won);
    }

    #[test]
    fn dying_as_the_countdown_ends_loses_the_run() {
        let mut app = run();
        app.add_systems(
            Update,
            (|player: Single<Entity, With<Player>>, mut commands: Commands| {
                commands.trigger(Hit {
                    entity: *player,
                    damage: f32::MAX,
                });
            })
            .in_set(Step::Collide),
        );
        nearly_end_wave(&mut app);
        run_frames(&mut app, 2);
        assert!(wave(&app).countdown.is_finished());
        assert_eq!(phase(&app), Phase::Lost);
    }

    #[test]
    fn a_pause_stops_the_countdown() {
        let mut app = run();
        run_frames(&mut app, 5);
        app.world_mut()
            .resource_mut::<NextState<Pause>>()
            .set(Pause::Paused);
        let before = wave(&app).countdown.remaining();
        run_frames(&mut app, 20);
        assert_eq!(wave(&app).countdown.remaining(), before);
        app.world_mut()
            .resource_mut::<NextState<Pause>>()
            .set(Pause::Running);
        run_frames(&mut app, 1);
        assert!(wave(&app).countdown.remaining() < before);
    }

    #[test]
    fn a_restarted_run_begins_at_wave_one() {
        for over in [Phase::Lost, Phase::Won] {
            let mut app = run();
            end_wave(&mut app);
            enter(&mut app, Phase::Fighting);
            assert_eq!(wave(&app).number, 2);
            enter(&mut app, over);
            app.world_mut()
                .resource_mut::<NextState<Screen>>()
                .set(Screen::Gameplay);
            enter(&mut app, Phase::Fighting);
            assert_eq!(readout(&mut app), "Wave 1/10   30 s");
        }
    }

    fn arrival(index: u32, player: Vec2) -> Vec2 {
        let level = Level::default();
        arrival_point(index, player, &level, &Ways::to(player, &level))
    }

    fn places_to_stand() -> impl Iterator<Item = Vec2> {
        let corner = Level::default().clamp(Vec2::splat(1e6), 16.0);
        let shares = [-1.0, -0.6, 0.0, 0.3, 1.0];
        shares
            .into_iter()
            .flat_map(move |x| shares.map(|y| corner * Vec2::new(x, y)))
    }

    #[test]
    fn enemies_arrive_inside_the_level_and_out_of_sight_but_near() {
        for player in places_to_stand() {
            let seen = frame(player, PICTURE);
            for index in 0..200 {
                let point = arrival(index, player);
                assert!(
                    Level::default().has_room(point, 0.0),
                    "{point} is outside the level"
                );
                let to_picture = point.distance(point.clamp(seen.min, seen.max));
                assert!((50.0..200.0).contains(&to_picture), "{point} for {player}");
            }
        }
    }

    #[test]
    fn enemies_arrive_out_of_sight_in_a_window_of_any_shape() {
        let Vec2 { x: wide, y: tall } = LARGEST_PICTURE;
        for size in [Vec2::new(wide, PICTURE.y), Vec2::new(PICTURE.x, tall)] {
            for player in places_to_stand() {
                let seen = frame(player, size).inflate(15.0);
                for index in 0..200 {
                    let point = arrival(index, player);
                    assert!(!seen.contains(point), "{point} for {player} in {size}");
                }
            }
        }
    }

    #[test]
    fn enemies_arrive_from_every_side_the_level_goes_on_at() {
        let from = |player: Vec2, side: Vec2| {
            let seen = frame(player, PICTURE);
            (0..30).any(|index| {
                let beyond = (arrival(index, player) - seen.center()) * side;
                beyond.element_sum() > (seen.half_size() * side.abs()).element_sum()
            })
        };
        let corner = Level::default().clamp(Vec2::splat(1e6), 16.0);
        for side in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
            assert!(from(Vec2::ZERO, side), "{side}");
            assert_eq!(from(corner, side), side.element_sum() < 0.0, "{side}");
        }
    }

    #[test]
    fn enemies_arrive_in_the_room_of_the_boss_out_of_sight_from_wherever_the_player_is() {
        for seed in 0..5 {
            let level = Level::for_boss(seed);
            for player in places_to_stand() {
                let player = level.clamp(player, 16.0);
                let ways = Ways::to(player, &level);
                let seen = frame(player, PICTURE);
                for index in 0..40 {
                    let point = arrival_point(index, player, &level, &ways);
                    let place = format!("{point} for {player} with seed {seed}");
                    assert!(level.has_room(point, WIDEST_BODY), "{place}");
                    assert!(!seen.contains(point), "{place}");
                }
            }
        }
    }

    #[test]
    fn a_boss_left_far_behind_stays_where_he_is() {
        let mut app = run();
        let far = Vec2::new(1760.0, 0.0);
        let boss = wave(&app).boss(far);
        let boss = app.world_mut().spawn(boss).id();
        run_frames(&mut app, 1);
        let at = app.world().get::<Transform>(boss).unwrap().translation;
        assert_eq!(at.truncate(), far);
    }

    #[test]
    fn enemies_arrive_in_a_maze_out_of_sight_with_a_way_to_the_player() {
        for seed in 0..10 {
            let level = Level::with_maze(seed);
            for player in places_to_stand() {
                let player = level.clamp(player, 16.0);
                let ways = Ways::to(player, &level);
                let seen = frame(player, PICTURE);
                for index in 0..40 {
                    let point = arrival_point(index, player, &level, &ways);
                    let place = format!("{point} for {player} with seed {seed}");
                    assert!(level.has_room(point, WIDEST_BODY), "{place}");
                    assert!(!seen.contains(point), "{place}");
                    assert!(ways.length(&level, point).is_some(), "{place}");
                }
            }
        }
    }
}
