//! A run of the game, from entering `Screen::Gameplay` until leaving it. Everything
//! a run spawns is gone once the screen is left.

mod arena;
pub mod autoplay;
mod bag;
mod bolt;
mod boss;
mod boss_readout;
mod camera;
mod combat;
mod debug_start;
mod dread;
mod enemy;
mod feedback;
mod gold;
mod hud;
mod items;
mod levels;
mod light;
mod looks;
mod map;
mod matter;
mod maze;
mod meadow;
mod menus;
mod obstacle;
mod player;
mod projectile;
mod shop;
mod sigil;
mod spell;
mod tally;
mod wand;
mod wand_readout;
mod waves;
mod ways;
mod workshop;

use std::time::Duration;

use bevy::prelude::*;

pub use camera::PICTURE;

use crate::{
    escape::{EscapeLayer, EscapePressed},
    screens::Screen,
};

const LONGEST_FRAME: Duration = Duration::from_millis(33);

/// Runs the game while `Screen::Gameplay` is active. Needs the screen state, and
/// `EscapePlugin` for Escape to pause or leave.
///
/// Slows down the app's virtual time when the frame rate falls below 30 per second.
pub struct GameplayPlugin;

impl Plugin for GameplayPlugin {
    fn build(&self, app: &mut App) {
        add_rules(app);
        app.add_plugins((
            arena::ArenaPlugin,
            boss_readout::BossReadoutPlugin,
            camera::CameraPlugin,
            feedback::FeedbackPlugin,
            hud::HudPlugin,
            map::MapPlugin,
            menus::MenusPlugin,
            sigil::SigilPlugin,
            tally::TallyPlugin,
            wand_readout::WandReadoutPlugin,
            workshop::WorkshopPlugin,
        ))
        .add_plugins((
            debug_start::DebugStartPlugin,
            light::LightPlugin,
            dread::DreadPlugin,
            looks::LooksPlugin,
            matter::MatterLooksPlugin,
            obstacle::ObstaclePlugin,
        ))
        .add_systems(OnEnter(Screen::Gameplay), listen_for_escape);
    }
}

/// Where a run stands. A run starts out fighting.
#[derive(SubStates, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[source(Screen = Screen::Gameplay)]
pub enum Phase {
    #[default]
    Fighting,
    /// Between two waves, with the player still alive.
    Break,
    Won,
    Lost,
}

/// Whether the fight is moving. Exists only during [`Phase::Fighting`].
#[derive(SubStates, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[source(Phase = Phase::Fighting)]
pub enum Pause {
    #[default]
    Running,
    Paused,
}

/// The order of the fight within a frame. Systems in these sets run only while the
/// fight is moving, so they stand still when it is paused or over.
#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Step {
    /// Bodies arrive and move.
    Move,
    /// Wands fire.
    Fire,
    /// Bodies that touch affect each other.
    Collide,
}

fn add_rules(app: &mut App) {
    add_run_flow(app);
    limit_frame_length(app);
    app.add_plugins((
        bag::BagPlugin,
        bolt::BoltPlugin,
        boss::BossPlugin,
        combat::CombatPlugin,
        enemy::EnemyPlugin,
        gold::GoldPlugin,
        levels::open_levels,
        matter::MatterPlugin,
        player::PlayerPlugin,
        projectile::ProjectilePlugin,
        shop::ShopPlugin,
        wand::WandPlugin,
        waves::WavesPlugin,
    ));
}

fn add_run_flow(app: &mut App) {
    app.add_sub_state::<Phase>()
        .add_sub_state::<Pause>()
        .init_resource::<arena::Level>()
        .configure_sets(
            Update,
            (Step::Move, Step::Fire, Step::Collide)
                .chain()
                .run_if(in_state(Pause::Running)),
        );
}

fn limit_frame_length(app: &mut App) {
    app.world_mut()
        .resource_mut::<Time<Virtual>>()
        .set_max_delta(LONGEST_FRAME);
}

fn listen_for_escape(mut commands: Commands) {
    commands
        .spawn((DespawnOnExit(Screen::Gameplay), EscapeLayer))
        .observe(pause_or_leave);
}

fn pause_or_leave(
    _: On<EscapePressed>,
    phase: Res<State<Phase>>,
    pause: Option<Res<State<Pause>>>,
    mut next_pause: ResMut<NextState<Pause>>,
    mut next_screen: ResMut<NextState<Screen>>,
) {
    match (phase.get(), pause.as_deref().map(State::get)) {
        (Phase::Fighting, Some(Pause::Paused)) => next_pause.set(Pause::Running),
        (Phase::Fighting, _) => next_pause.set(Pause::Paused),
        (Phase::Break, _) => {}
        (Phase::Won | Phase::Lost, _) => next_screen.set(Screen::Main),
    }
}

#[cfg(test)]
mod testing {
    use bevy::{
        app::Plugins, ecs::schedule::SingleThreadedExecutor, state::app::StatesPlugin,
        time::TimeUpdateStrategy,
    };

    use super::*;

    pub const FRAME: f32 = 0.1;

    pub fn playing<M>(plugins: impl Plugins<M>) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
                FRAME,
            )))
            .init_resource::<ButtonInput<KeyCode>>()
            .insert_state(Screen::Gameplay);
        add_run_flow(&mut app);
        app.add_plugins(plugins);
        for (_, schedule) in app.world_mut().resource_mut::<Schedules>().iter_mut() {
            schedule.set_executor(SingleThreadedExecutor::new());
        }
        app.update();
        app
    }

    pub fn run_frames(app: &mut App, frames: usize) {
        for _ in 0..frames {
            app.update();
        }
    }

    pub fn count<C: Component>(app: &mut App) -> usize {
        app.world_mut().query::<&C>().iter(app.world()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::{testing::*, *};
    use crate::escape::{EscapePlugin, press_escape};

    fn escapable(app: &mut App) {
        app.add_systems(OnEnter(Screen::Gameplay), listen_for_escape);
    }

    #[derive(Resource, Default)]
    struct Ticks(u32);

    #[test]
    fn escape_stops_the_fight_and_a_second_escape_resumes_it() {
        let mut app = playing((EscapePlugin, escapable));
        app.init_resource::<Ticks>().add_systems(
            Update,
            (|mut ticks: ResMut<Ticks>| ticks.0 += 1).in_set(Step::Move),
        );
        press_escape(app.world_mut(), false);
        run_frames(&mut app, 3);
        assert_eq!(app.world().resource::<Ticks>().0, 0);
        press_escape(app.world_mut(), false);
        run_frames(&mut app, 3);
        assert_eq!(app.world().resource::<Ticks>().0, 3);
    }

    #[test]
    fn escape_leaves_a_run_that_is_over() {
        for over in [Phase::Lost, Phase::Won] {
            let mut app = playing((EscapePlugin, escapable));
            app.world_mut().resource_mut::<NextState<Phase>>().set(over);
            app.update();
            press_escape(app.world_mut(), false);
            app.update();
            assert_eq!(*app.world().resource::<State<Screen>>(), Screen::Main);
        }
    }

    #[test]
    fn escape_does_nothing_between_waves() {
        let mut app = playing((EscapePlugin, escapable));
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(Phase::Break);
        app.update();
        press_escape(app.world_mut(), false);
        app.update();
        assert_eq!(*app.world().resource::<State<Screen>>(), Screen::Gameplay);
        assert_eq!(*app.world().resource::<State<Phase>>(), Phase::Break);
    }

    #[test]
    fn a_spark_hits_an_enemy_in_its_way_at_a_low_frame_rate() {
        for distance in 40..140 {
            let mut app = playing((
                combat::CombatPlugin,
                projectile::ProjectilePlugin,
                limit_frame_length,
            ));
            let still = enemy::Enemy {
                speed: 0.0,
                damage: 0.0,
            };
            let at = Vec2::new(distance as f32, 0.0);
            let target = app.world_mut().spawn(enemy::enemy(still, 100.0, at)).id();
            let cast = spell::next_cast(&[Some(spell::Spell::Spark)], 0).unwrap();
            projectile::release(
                cast.shots,
                Vec2::ZERO,
                Vec2::X,
                &arena::Level::default(),
                &mut app.world_mut().commands(),
            );
            run_frames(&mut app, 12);
            let health = app.world().get::<combat::Health>(target).unwrap();
            assert!(health.current < health.max, "missed at {distance}");
        }
    }
}
