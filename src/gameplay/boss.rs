//! The boss: a huge enemy that walks slowly, warns, and then charges. Killing him wins the
//! run.

use std::time::Duration;

use bevy::prelude::*;

use super::{
    Phase, Step,
    arena::Level,
    combat::{Health, Killed, Radius},
    enemy::{Enemy, KeepApart, Kind, WalkedFrom, enemy_of_kind},
    player::Player,
};

const WALK_TIME: Duration = Duration::from_millis(2500);
const WARNING_TIME: Duration = Duration::from_secs(1);
const CHARGE_TIME: Duration = Duration::from_secs(1);
const CHARGE_SPEED: f32 = 600.0;
const LEAST_PROGRESS: f32 = 0.5;

/// Moves the boss and ends the run with him. Needs the plugin of the other enemies.
pub struct BossPlugin;

impl Plugin for BossPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BossKilled>()
            .add_observer(win_run)
            .add_systems(OnEnter(Phase::Fighting), forget_kill)
            .add_systems(Update, stalk.in_set(Step::Move).before(KeepApart));
    }
}

/// Whether the boss was killed in the fight that is going on, or in the last one once it is
/// over.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BossKilled(pub bool);

/// Walks straight towards the player, so he needs a level in which nothing stands in his
/// way.
#[derive(Component)]
pub struct Boss {
    doing: Doing,
    left: Timer,
}

#[derive(Clone, Copy)]
enum Doing {
    Walking,
    Warning(Dir2),
    Charging(Dir2),
}

impl Boss {
    fn new() -> Self {
        Self::about_to(Doing::Walking)
    }

    fn about_to(doing: Doing) -> Self {
        let time = match doing {
            Doing::Walking => WALK_TIME,
            Doing::Warning(_) => WARNING_TIME,
            Doing::Charging(_) => CHARGE_TIME,
        };
        Self {
            doing,
            left: Timer::new(time, TimerMode::Once),
        }
    }

    fn next(&self, to_player: Vec2) -> Self {
        Self::about_to(match self.doing {
            Doing::Walking => Doing::Warning(Dir2::new(to_player).unwrap_or(Dir2::X)),
            Doing::Warning(direction) => Doing::Charging(direction),
            Doing::Charging(_) => Doing::Walking,
        })
    }

    /// Where a charge leads from where it starts, if no wall ends it earlier. Known from
    /// the beginning of the warning until the charge is over, and the same all the time.
    pub fn charge(&self) -> Option<Vec2> {
        match self.doing {
            Doing::Walking => None,
            Doing::Warning(direction) | Doing::Charging(direction) => {
                Some(direction * CHARGE_SPEED * CHARGE_TIME.as_secs_f32())
            }
        }
    }

    /// How much of the warning before a charge is over, from zero to one. `None` while he
    /// does not warn.
    pub fn warning(&self) -> Option<f32> {
        matches!(self.doing, Doing::Warning(_)).then(|| self.left.fraction())
    }
}

/// A complete boss to spawn at `position`, lasting until he is killed or the fight ends.
/// `grunt` and `grunt_health` are what a grunt would have.
pub fn boss(grunt: Enemy, grunt_health: f32, position: Vec2) -> impl Bundle {
    (
        enemy_of_kind(Kind::Boss, grunt, grunt_health, position),
        Boss::new(),
    )
}

fn stalk(
    time: Res<Time>,
    level: Res<Level>,
    player: Single<&Transform, (With<Player>, Without<Boss>)>,
    mut bosses: Query<(&mut Boss, &mut Transform, &mut WalkedFrom, &Enemy, &Radius)>,
) {
    let player = player.translation.truncate();
    for (mut boss, mut transform, mut walked_from, enemy, radius) in &mut bosses {
        let from = transform.translation.truncate();
        walked_from.0 = from;
        let seconds = time.delta_secs();
        let to = match boss.doing {
            Doing::Walking => from.move_towards(player, enemy.speed * seconds),
            Doing::Warning(_) => from,
            Doing::Charging(direction) => from + direction * CHARGE_SPEED * seconds,
        };
        let at = level.walk(from, to, radius.0);
        transform.translation = at.extend(transform.translation.z);

        let is_stopped = match boss.doing {
            Doing::Charging(direction) => {
                (at - from).dot(*direction) < LEAST_PROGRESS * CHARGE_SPEED * seconds
            }
            _ => false,
        };
        if boss.left.tick(time.delta()).is_finished() || is_stopped {
            *boss = boss.next(player - at);
        }
    }
}

fn forget_kill(mut boss_killed: ResMut<BossKilled>) {
    boss_killed.0 = false;
}

fn win_run(
    killed: On<Killed>,
    bosses: Query<(), With<Boss>>,
    player: Single<&Health, With<Player>>,
    mut boss_killed: ResMut<BossKilled>,
    mut next: ResMut<NextState<Phase>>,
) {
    if !bosses.contains(killed.entity) {
        return;
    }
    boss_killed.0 = true;
    if player.current > 0.0 {
        next.set(Phase::Won);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        combat::{CombatPlugin, Hit},
        enemy::{self, EnemyPlugin},
        player::{self, PlayerPlugin},
        testing::{FRAME, playing, run_frames},
    };

    const GRUNT: Enemy = Enemy {
        speed: 100.0,
        damage: 10.0,
    };
    const START: Vec2 = Vec2::new(480.0, 0.0);

    fn fight_at(start: Vec2) -> (App, Entity) {
        let mut app = playing((CombatPlugin, PlayerPlugin, EnemyPlugin, BossPlugin));
        app.insert_resource(Level::for_boss(1));
        let boss = app.world_mut().spawn(boss(GRUNT, 10.0, start)).id();
        (app, boss)
    }

    fn at(app: &App, entity: Entity) -> Vec2 {
        let transform = app.world().get::<Transform>(entity).unwrap();
        transform.translation.truncate()
    }

    fn player(app: &mut App) -> Entity {
        app.world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap()
    }

    fn player_health(app: &mut App) -> f32 {
        let player = player(app);
        app.world().get::<Health>(player).unwrap().current
    }

    fn put_player_at(app: &mut App, place: Vec2) {
        let player = player(app);
        let mut transform = app.world_mut().get_mut::<Transform>(player).unwrap();
        transform.translation = place.extend(0.0);
    }

    fn doing(app: &App, boss: Entity) -> Doing {
        app.world().get::<Boss>(boss).unwrap().doing
    }

    fn run_until(app: &mut App, boss: Entity, is_it: impl Fn(Doing) -> bool) {
        for _ in 0..100 {
            if is_it(doing(app, boss)) {
                return;
            }
            run_frames(app, 1);
        }
        panic!("the boss never got there");
    }

    fn warns(doing: Doing) -> bool {
        matches!(doing, Doing::Warning(_))
    }

    fn charges(doing: Doing) -> bool {
        matches!(doing, Doing::Charging(_))
    }

    fn walks(doing: Doing) -> bool {
        matches!(doing, Doing::Walking)
    }

    #[test]
    fn he_walks_slowly_then_stands_for_a_second_and_charges_faster_than_the_player() {
        let (mut app, boss) = fight_at(START);
        run_frames(&mut app, 10);
        let walked = at(&app, boss).distance(START);
        assert!((walked - 50.0).abs() < 1.0, "{walked}");

        run_until(&mut app, boss, warns);
        let stands = at(&app, boss);
        let warned = (0..).take_while(|_| {
            let is_warning = warns(doing(&app, boss));
            if is_warning {
                assert_eq!(at(&app, boss), stands);
                run_frames(&mut app, 1);
            }
            is_warning
        });
        assert!((9..=11).contains(&warned.count()));

        let speed = player::Stats::default().speed;
        run_frames(&mut app, 2);
        let charged = at(&app, boss).distance(stands);
        assert!(charged > 2.0 * speed * 2.0 * FRAME, "{charged}");
    }

    #[test]
    fn he_charges_again_and_again() {
        let (mut app, boss) = fight_at(START);
        for _ in 0..3 {
            run_until(&mut app, boss, charges);
            run_until(&mut app, boss, walks);
        }
    }

    fn health_lost_in_a_charge(aside: Vec2) -> f32 {
        let (mut app, boss) = fight_at(START);
        run_until(&mut app, boss, warns);
        let before = player_health(&mut app);
        put_player_at(&mut app, aside);
        run_until(&mut app, boss, charges);
        run_until(&mut app, boss, walks);
        before - player_health(&mut app)
    }

    #[test]
    fn a_charge_hits_who_stays_and_misses_who_steps_aside_once_he_warns() {
        let step = Kind::Boss.traits().radius + player::RADIUS + 5.0;
        assert!(health_lost_in_a_charge(Vec2::ZERO) > 0.0);
        for side in [Vec2::Y, Vec2::NEG_Y] {
            assert_eq!(health_lost_in_a_charge(side * step), 0.0);
        }
        let needed = step / player::Stats::default().speed;
        assert!(needed < WARNING_TIME.as_secs_f32() / 2.0, "{needed}");
    }

    #[test]
    fn a_charge_is_a_straight_line_also_through_a_crowd() {
        let (mut app, boss) = fight_at(START);
        run_until(&mut app, boss, warns);
        let harmless = Enemy {
            damage: 0.0,
            ..GRUNT
        };
        for index in 0..12 {
            let row = Vec2::new(50.0 * index as f32 - 200.0, 8.0 * (index % 3) as f32);
            app.world_mut().spawn(enemy::enemy(harmless, 1000.0, row));
        }
        run_until(&mut app, boss, charges);
        let from = at(&app, boss);
        let charge = app.world().get::<Boss>(boss).unwrap().charge().unwrap();
        while charges(doing(&app, boss)) {
            let aside = (at(&app, boss) - from).perp_dot(charge.normalize());
            assert!(aside.abs() < 12.0, "{aside}");
            run_frames(&mut app, 1);
        }
        assert!(at(&app, boss).distance(from) > 0.8 * charge.length());
    }

    #[test]
    fn he_stays_in_his_room_and_reaches_a_player_anywhere_at_its_wall() {
        for turn in 0..12 {
            let towards = Vec2::from_angle(turn as f32) * 2000.0;
            let (mut app, boss) = fight_at(START);
            let level = Level::for_boss(1);
            let corner = level.clamp(towards, player::RADIUS);
            put_player_at(&mut app, corner);
            let player = player(&mut app);
            app.world_mut().entity_mut(player).insert(Health::full(1e6));
            let full = player_health(&mut app);
            for _ in 0..400 {
                run_frames(&mut app, 1);
                let radius = Kind::Boss.traits().radius;
                assert!(level.has_room(at(&app, boss), radius), "turn {turn}");
            }
            assert!(player_health(&mut app) < full, "turn {turn}");
        }
    }

    fn kill(app: &mut App, entity: Entity) {
        app.world_mut().trigger(Hit {
            entity,
            damage: f32::MAX,
        });
        run_frames(app, 1);
    }

    fn is_killed(app: &App) -> bool {
        app.world().resource::<BossKilled>().0
    }

    fn phase(app: &App) -> Phase {
        *app.world().resource::<State<Phase>>().get()
    }

    #[test]
    fn killing_him_wins_the_run_at_once_and_killing_another_enemy_does_not() {
        let (mut app, boss) = fight_at(START);
        let grunt = enemy::enemy(GRUNT, 10.0, -START);
        let grunt = app.world_mut().spawn(grunt).id();
        kill(&mut app, grunt);
        assert_eq!(phase(&app), Phase::Fighting);
        assert!(!is_killed(&app));
        kill(&mut app, boss);
        assert_eq!(phase(&app), Phase::Won);
        assert!(is_killed(&app));
    }

    #[test]
    fn a_new_fight_begins_with_the_boss_not_killed() {
        let (mut app, boss) = fight_at(START);
        kill(&mut app, boss);
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(Phase::Fighting);
        run_frames(&mut app, 1);
        assert!(!is_killed(&app));
    }

    #[test]
    fn a_player_who_dies_together_with_him_loses() {
        for is_player_first in [true, false] {
            let (mut app, boss) = fight_at(START);
            let player = player(&mut app);
            let both = if is_player_first {
                [player, boss]
            } else {
                [boss, player]
            };
            for entity in both {
                app.world_mut().trigger(Hit {
                    entity,
                    damage: f32::MAX,
                });
            }
            run_frames(&mut app, 1);
            assert_eq!(phase(&app), Phase::Lost);
            assert!(is_killed(&app));
        }
    }
}
