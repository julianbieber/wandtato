//! Plays whole runs by itself, without a window and faster than real time, and tells
//! how they went. For judging whether the game's numbers make a run winnable.

use std::{fmt, time::Duration};

use bevy::{
    ecs::schedule::SingleThreadedExecutor, prelude::*, state::app::StatesPlugin,
    time::TimeUpdateStrategy,
};

use super::{
    Phase, add_rules,
    arena::Level,
    bag::Bag,
    bolt::Bolt,
    combat::{Health, Killed, Radius},
    debug_start::let_player_feel,
    enemy::Enemy,
    gold::{Gold, GoldPiece},
    items::Item,
    levels::MazeSeed,
    matter::Grains,
    player::{Player, Stats},
    shop::{OfferSeed, Shop},
    spell::Spell,
    wand::Wand,
    waves::WAVES,
    ways::Ways,
};
use crate::screens::Screen;

const FRAMES_PER_SECOND: f64 = 60.0;

const LOOK_AHEAD: [f32; 3] = [0.1, 0.25, 0.45];
const WARY_DISTANCE: f32 = 30.0;
const WALL_MARGIN: f32 = 90.0;
const WALL_DREAD: f32 = 1.0;
const FIRE_SEEN_WITHIN: f32 = 200.0;
const FIRE_MARGIN: f32 = 10.0;
const FLAMES_OF_A_FULL_DREAD: f32 = 12.0;
const FIRE_DREAD: f32 = 2.0;
const GOLD_PULL: f32 = 3.0;

const UP: KeyCode = KeyCode::KeyW;
const LEFT: KeyCode = KeyCode::KeyA;
const DOWN: KeyCode = KeyCode::KeyS;
const RIGHT: KeyCode = KeyCode::KeyD;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Autoplayer {
    Still,
    Mover,
}

/// How a run went. Displays as one row under [`table_head`].
#[derive(Clone, PartialEq, Debug)]
pub struct Report {
    player: Autoplayer,
    seed: u64,
    won: bool,
    waves: Vec<WaveReport>,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct WaveReport {
    kills: u32,
    gold: u32,
    health_lost: f32,
}

/// Plays one run for every seed with every kind of player, player by player in the order
/// of `seeds`, each when its report is asked for. The same seed and player always give
/// the same report.
pub fn play_all(seeds: &[u64]) -> impl Iterator<Item = Report> {
    [Autoplayer::Still, Autoplayer::Mover]
        .into_iter()
        .flat_map(|player| seeds.iter().map(move |&seed| play(player, seed)))
}

fn play(player: Autoplayer, seed: u64) -> Report {
    let mut app = run_of(player, seed);
    app.update();
    while matches!(phase(&app), Phase::Fighting | Phase::Break) {
        app.update();
    }
    Report {
        player,
        seed,
        won: phase(&app) == Phase::Won,
        waves: app.world().resource::<Tally>().0.clone(),
    }
}

fn phase(app: &App) -> Phase {
    *app.world().resource::<State<Phase>>().get()
}

fn run_of(player: Autoplayer, seed: u64) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / FRAMES_PER_SECOND,
        )))
        .init_resource::<ButtonInput<KeyCode>>()
        .insert_resource(OfferSeed::new(seed))
        .insert_resource(MazeSeed(Some(seed)))
        .insert_state(Screen::Gameplay);
    add_rules(&mut app);
    let_player_feel(&mut app);
    add_player(player, &mut app);
    add_tally(&mut app);
    take_turns(&mut app);
    app
}

fn take_turns(app: &mut App) {
    for (_, schedule) in app.world_mut().resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(SingleThreadedExecutor::new());
    }
}

fn add_player(player: Autoplayer, app: &mut App) {
    match player {
        Autoplayer::Still => {
            app.add_systems(OnEnter(Phase::Break), start_next_wave);
        }
        Autoplayer::Mover => {
            app.add_systems(PreUpdate, steer.run_if(in_state(Phase::Fighting)))
                .add_systems(Update, visit_shop.run_if(in_state(Phase::Break)));
        }
    }
}

fn start_next_wave(mut next: ResMut<NextState<Phase>>) {
    next.set(Phase::Fighting);
}

fn steer(
    level: Res<Level>,
    ways: Res<Ways>,
    player: Single<(&Transform, &Radius, &Stats), With<Player>>,
    threats: Query<(&Transform, &Radius), Or<(With<Enemy>, With<Bolt>)>>,
    pieces: Query<&Transform, With<GoldPiece>>,
    grains: Res<Grains>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
) {
    let (at, radius, stats) = *player;
    let at = at.translation.truncate();
    let nearest_gold = pieces
        .iter()
        .map(|piece| piece.translation.truncate())
        .filter_map(|piece| Some((ways.length(&level, piece)?, piece)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, piece)| piece);
    let view = View {
        level: &level,
        at,
        radius: radius.0,
        speed: stats.speed,
        threats: threats
            .iter()
            .map(|(at, radius)| (at.translation.truncate(), radius.0))
            .filter(|(threat, _)| level.has_free_line(at, *threat, 0.0))
            .collect(),
        flames: grains
            .burning()
            .map(|(flame, _)| flame)
            .filter(|flame| flame.distance(at) < FIRE_SEEN_WITHIN)
            .collect(),
        goal: nearest_gold.and_then(|gold| ways.step_from_player(&level, gold, radius.0)),
    };
    keys.release_all();
    for key in view.best_keys() {
        keys.press(*key);
    }
}

struct View<'a> {
    level: &'a Level,
    at: Vec2,
    radius: f32,
    speed: f32,
    threats: Vec<(Vec2, f32)>,
    flames: Vec<Vec2>,
    goal: Option<Vec2>,
}

impl View<'_> {
    fn best_keys(&self) -> &'static [KeyCode] {
        const CHOICES: [(&[KeyCode], Vec2); 9] = [
            (&[], Vec2::ZERO),
            (&[UP], Vec2::Y),
            (&[UP, RIGHT], Vec2::ONE),
            (&[RIGHT], Vec2::X),
            (&[DOWN, RIGHT], Vec2::new(1.0, -1.0)),
            (&[DOWN], Vec2::NEG_Y),
            (&[DOWN, LEFT], Vec2::NEG_ONE),
            (&[LEFT], Vec2::NEG_X),
            (&[UP, LEFT], Vec2::new(-1.0, 1.0)),
        ];
        CHOICES
            .into_iter()
            .map(|(keys, towards)| (keys, self.dread(towards.normalize_or_zero())))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(&[], |(keys, _)| keys)
    }

    fn dread(&self, direction: Vec2) -> f32 {
        let danger: f32 = LOOK_AHEAD
            .iter()
            .map(|seconds| {
                let there = self.at + direction * self.speed * *seconds;
                self.danger_at(self.level.walk(self.at, there, self.radius))
            })
            .sum();
        danger - GOLD_PULL * direction.dot(self.towards_goal())
    }

    fn danger_at(&self, there: Vec2) -> f32 {
        let threats: f32 = self
            .threats
            .iter()
            .map(|(at, radius)| {
                let gap = (there.distance(*at) - radius - self.radius).max(1.0);
                (WARY_DISTANCE / gap).powi(2)
            })
            .sum();
        let into_margin = (WALL_MARGIN - self.level.clearance(there)).max(0.0);
        let is_near = |flame: &&Vec2| flame.distance(there) < self.radius + FIRE_MARGIN;
        let flames = self.flames.iter().filter(is_near).count() as f32;
        threats
            + into_margin / WALL_MARGIN * WALL_DREAD
            + (flames / FLAMES_OF_A_FULL_DREAD).min(1.0) * FIRE_DREAD
    }

    fn towards_goal(&self) -> Vec2 {
        self.goal
            .map_or(Vec2::ZERO, |goal| (goal - self.at).normalize_or_zero())
    }
}

fn visit_shop(
    mut shop: ResMut<Shop>,
    mut gold: ResMut<Gold>,
    mut bag: ResMut<Bag>,
    player: Single<(Entity, &mut Health, &mut Stats), With<Player>>,
    mut wands: Query<&mut Wand>,
    mut commands: Commands,
    mut next: ResMut<NextState<Phase>>,
) {
    for mut wand in &mut wands {
        fill(&mut wand, &mut bag);
    }
    let (player, mut health, mut stats) = player.into_inner();
    let has_room = wands.iter().any(|wand| wand.slots().contains(&None));
    let affordable = (0..shop.spells().len()).find(|&place| shop.can_buy_spell(place, *gold, &bag));
    if let Some(design) = shop.buy_wand(&mut gold, wands.iter().len()) {
        commands.spawn((Wand::empty(design), ChildOf(player)));
    } else if let Some(place) = affordable.filter(|_| has_room) {
        shop.buy_spell(place, &mut gold, &mut bag);
    } else if shop.can_buy_item(*gold) {
        shop.buy_item(&mut gold, &mut health, &mut stats);
    } else if gold.0 >= shop.reroll_price() + dearest_item() {
        shop.reroll(&mut gold);
    } else {
        next.set(Phase::Fighting);
    }
}

fn dearest_item() -> u32 {
    Item::ALL.into_iter().map(Item::price).max().unwrap_or(0)
}

fn fill(wand: &mut Wand, bag: &mut Bag) {
    let mut spells: Vec<Spell> = wand.slots().iter().copied().flatten().collect();
    let held = spells.len();
    for place in 0..bag.places().len() {
        if spells.len() < wand.slots().len() {
            spells.extend(bag.put(place, None));
        }
    }
    if spells.len() == held {
        return;
    }
    spells.sort_by_key(|spell| is_projectile(*spell));
    for slot in 0..wand.slots().len() {
        wand.put(slot, spells.get(slot).copied());
    }
}

fn is_projectile(spell: Spell) -> bool {
    match spell {
        Spell::Spark
        | Spell::Bomb
        | Spell::OilFlask
        | Spell::WaterFlask
        | Spell::FrostShard
        | Spell::Lightning
        | Spell::Gust
        | Spell::TriggerSpark => true,
        Spell::DoubleCast
        | Spell::TripleCast
        | Spell::DamageUp
        | Spell::Bounce
        | Spell::Pierce
        | Spell::Homing
        | Spell::FireTrail => false,
    }
}

#[derive(Resource, Default)]
struct Tally(Vec<WaveReport>);

impl Tally {
    fn wave(&mut self) -> &mut WaveReport {
        self.0.last_mut().expect("a run starts with a wave")
    }
}

fn add_tally(app: &mut App) {
    app.init_resource::<Tally>()
        .add_observer(count_kill)
        .add_systems(OnEnter(Phase::Fighting), open_wave)
        .add_systems(PostUpdate, compare_with_last_frame);
}

fn open_wave(mut tally: ResMut<Tally>) {
    tally.0.push(WaveReport::default());
}

fn count_kill(killed: On<Killed>, enemies: Query<(), With<Enemy>>, mut tally: ResMut<Tally>) {
    if enemies.contains(killed.entity) {
        tally.wave().kills += 1;
    }
}

fn compare_with_last_frame(
    health: Single<&Health, With<Player>>,
    gold: Res<Gold>,
    mut last: Local<(f32, u32)>,
    mut tally: ResMut<Tally>,
) {
    let now = (health.current, gold.0);
    let (health, gold) = std::mem::replace(&mut *last, now);
    let wave = tally.wave();
    wave.health_lost += (health - now.0).max(0.0);
    wave.gold += now.1.saturating_sub(gold);
}

/// The two lines that go above the rows of [`Report`]s.
pub fn table_head() -> String {
    let waves: String = (1..=WAVES).map(|wave| format!(" {wave:>11}")).collect();
    format!(
        "In each wave: kills/gold collected/health lost\n{:<6} {:>6} {:>4} {:<6}{waves}",
        "player", "seed", "wave", "result"
    )
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let player = match self.player {
            Autoplayer::Still => "still",
            Autoplayer::Mover => "mover",
        };
        let result = if self.won { "won" } else { "lost" };
        let reached = self.waves.len();
        write!(f, "{player:<6} {:>6} {reached:>4} {result:<6}", self.seed)?;
        for wave in &self.waves {
            let cell = format!("{}/{}/{:.0}", wave.kills, wave.gold, wave.health_lost);
            write!(f, " {cell:>11}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{combat::Hit, enemy::enemy, testing::run_frames};

    fn open_field(level: &Level) -> View<'_> {
        View {
            level,
            at: Vec2::ZERO,
            radius: 16.0,
            speed: 260.0,
            threats: Vec::new(),
            flames: Vec::new(),
            goal: None,
        }
    }

    fn enter(app: &mut App, phase: Phase) {
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(phase);
        app.update();
    }

    fn player(app: &mut App) -> Entity {
        app.world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap()
    }

    fn shop_until_the_next_wave(app: &mut App) {
        enter(app, Phase::Break);
        for _ in 0..1000 {
            if phase(app) == Phase::Fighting {
                return;
            }
            app.update();
        }
        panic!("the break never ended");
    }

    #[test]
    fn the_same_seed_and_player_give_the_same_report() {
        let twice = [(); 2].map(|()| play_all(&[3]).collect::<Vec<_>>());
        assert_eq!(twice[0], twice[1]);
        assert!(twice[0].iter().all(|report| !report.waves.is_empty()));
    }

    #[test]
    fn a_still_player_stays_in_the_middle_and_buys_nothing() {
        let mut app = run_of(Autoplayer::Still, 1);
        run_frames(&mut app, 300);
        app.insert_resource(Gold(500));
        shop_until_the_next_wave(&mut app);
        assert_eq!(app.world().resource::<Gold>().0, 500);
        let player = player(&mut app);
        let at = app.world().get::<Transform>(player).unwrap().translation;
        assert_eq!(at.truncate(), Vec2::ZERO);
    }

    #[test]
    fn a_mover_steps_away_from_an_enemy() {
        let level = Level::default();
        let view = View {
            threats: vec![(Vec2::new(60.0, 0.0), 12.0)],
            ..open_field(&level)
        };
        let keys = view.best_keys();
        assert!(keys.contains(&LEFT), "{keys:?}");
    }

    #[test]
    fn a_mover_walks_to_its_goal() {
        let level = Level::default();
        let view = View {
            goal: Some(Vec2::new(0.0, -200.0)),
            ..open_field(&level)
        };
        assert_eq!(view.best_keys(), [DOWN]);
    }

    #[test]
    fn a_mover_leaves_gold_beside_an_enemy() {
        let level = Level::default();
        let view = View {
            goal: Some(Vec2::new(60.0, 0.0)),
            threats: vec![(Vec2::new(60.0, 0.0), 12.0)],
            ..open_field(&level)
        };
        let keys = view.best_keys();
        assert!(!keys.contains(&RIGHT), "{keys:?}");
    }

    #[test]
    fn a_mover_moves_by_holding_keys() {
        let mut app = run_of(Autoplayer::Mover, 1);
        run_frames(&mut app, 900);
        let player = player(&mut app);
        let at = app.world().get::<Transform>(player).unwrap().translation;
        assert_ne!(at.truncate(), Vec2::ZERO);
    }

    #[test]
    fn a_mover_with_gold_buys_wands_and_fills_them_before_the_next_wave() {
        let mut app = run_of(Autoplayer::Mover, 1);
        app.update();
        app.insert_resource(Gold(500));
        shop_until_the_next_wave(&mut app);
        let wanted = app.world().resource::<Shop>().reroll_price() + dearest_item();
        assert!(app.world().resource::<Gold>().0 < wanted);
        assert!(
            app.world()
                .resource::<Bag>()
                .places()
                .iter()
                .all(Option::is_none)
        );
        let mut wands = app.world_mut().query::<&Wand>();
        assert_eq!(wands.iter(app.world()).len(), 3);
        for wand in wands.iter(app.world()) {
            assert!(wand.slots().iter().all(Option::is_some));
        }
    }

    #[test]
    fn spells_that_change_others_go_in_front_of_the_projectiles() {
        let mut app = run_of(Autoplayer::Mover, 1);
        app.update();
        app.world_mut()
            .resource_mut::<Bag>()
            .put(0, Some(Spell::DamageUp));
        shop_until_the_next_wave(&mut app);
        let wand = app
            .world_mut()
            .query::<&Wand>()
            .single(app.world())
            .unwrap();
        let expected = [
            Spell::DoubleCast,
            Spell::DamageUp,
            Spell::Spark,
            Spell::Spark,
        ];
        assert_eq!(wand.slots(), expected.map(Some));
    }

    #[test]
    fn a_report_counts_every_wave_on_its_own() {
        let mut app = run_of(Autoplayer::Still, 1);
        app.update();
        let player = player(&mut app);
        for (damage, gold) in [(30.0, 4), (45.0, 2)] {
            let still = Enemy {
                speed: 0.0,
                damage: 0.0,
            };
            let target = app
                .world_mut()
                .spawn(enemy(still, 10.0, Vec2::new(500.0, 0.0)))
                .id();
            for (entity, damage) in [(player, damage), (target, 10.0)] {
                app.world_mut().trigger(Hit { entity, damage });
            }
            app.world_mut().resource_mut::<Gold>().0 += gold;
            app.update();
            enter(&mut app, Phase::Break);
            run_frames(&mut app, 2);
            assert_eq!(phase(&app), Phase::Fighting);
        }
        let expected =
            [(1, 4, 30.0), (1, 2, 45.0), (0, 0, 0.0)].map(|(kills, gold, lost)| WaveReport {
                kills,
                gold,
                health_lost: lost,
            });
        assert_eq!(app.world().resource::<Tally>().0, expected);
    }

    #[test]
    fn a_row_shows_the_wave_reached_the_result_and_every_wave() {
        let wave = WaveReport {
            kills: 30,
            gold: 12,
            health_lost: 100.0,
        };
        let report = Report {
            player: Autoplayer::Mover,
            seed: 7,
            won: false,
            waves: vec![wave; 2],
        };
        let row = report.to_string();
        let cells: Vec<&str> = row.split_whitespace().collect();
        assert_eq!(cells, ["mover", "7", "2", "lost", "30/12/100", "30/12/100"]);
    }

    #[test]
    fn a_mover_walks_through_the_maze_to_gold_in_another_room() {
        for seed in 1..4 {
            let mut app = run_of(Autoplayer::Mover, seed);
            app.update();
            app.insert_resource(Level::with_maze(seed));
            let mut laid = app.world_mut().query_filtered::<Entity, With<GoldPiece>>();
            let laid: Vec<Entity> = laid.iter(app.world()).collect();
            for piece in laid {
                app.world_mut().despawn(piece);
            }
            let level = app.world().resource::<Level>();
            let far = level.clamp(Vec2::new(1000.0, 500.0), 16.0);
            assert!(!level.has_free_line(Vec2::ZERO, far, 0.0));
            let piece = app
                .world_mut()
                .spawn(crate::gameplay::gold::gold_piece(far));
            let piece = piece.id();
            for _ in 0..1500 {
                let mut enemies = app.world_mut().query_filtered::<Entity, With<Enemy>>();
                let enemies: Vec<Entity> = enemies.iter(app.world()).collect();
                for enemy in enemies {
                    app.world_mut().despawn(enemy);
                }
                app.update();
            }
            assert!(app.world().get_entity(piece).is_err(), "seed {seed}");
        }
    }
}
