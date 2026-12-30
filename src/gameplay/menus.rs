//! The panels shown over a run that is standing still.

use bevy::{
    feathers::{
        controls::FeathersButton,
        theme::{ThemeBackgroundColor, ThemedText},
        tokens,
    },
    prelude::*,
    ui_widgets::Activate,
};

use super::{Pause, Phase};
use crate::screens::Screen;

pub struct MenusPlugin;

impl Plugin for MenusPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Pause::Paused), show_pause)
            .add_systems(OnEnter(Phase::Break), show_break)
            .add_systems(OnEnter(Phase::Won), show_won)
            .add_systems(OnEnter(Phase::Lost), show_lost);
    }
}

fn show_pause(mut commands: Commands) {
    commands.spawn_scene(bsn! {
        DespawnOnExit<Pause>(Pause::Paused)
        @panel()
        Children [
            Text("Paused")
            --
            @FeathersButton { @caption: bsn! { Text("Resume") ThemedText } }
            on(resume)
            --
            @FeathersButton { @caption: bsn! { Text("Leave run") ThemedText } }
            on(leave)
        ]
    });
}

fn show_break(mut commands: Commands) {
    commands.spawn_scene(bsn! {
        DespawnOnExit<Phase>(Phase::Break)
        @panel()
        Children [
            Text("Wave survived")
            --
            @FeathersButton { @caption: bsn! { Text("Next wave") ThemedText } }
            on(start_next_wave)
            --
            @FeathersButton { @caption: bsn! { Text("Leave run") ThemedText } }
            on(leave)
        ]
    });
}

fn show_won(mut commands: Commands) {
    commands.spawn_scene(run_over(Phase::Won, "You survived every wave"));
}

fn show_lost(mut commands: Commands) {
    commands.spawn_scene(run_over(Phase::Lost, "You died"));
}

fn run_over(phase: Phase, title: &'static str) -> impl Scene {
    bsn! {
        DespawnOnExit<Phase>({phase})
        @panel()
        Children [
            Text({title})
            --
            @FeathersButton { @caption: bsn! { Text("Try again") ThemedText } }
            on(restart)
            --
            @FeathersButton { @caption: bsn! { Text("Main menu") ThemedText } }
            on(leave)
        ]
    }
}

fn panel() -> impl Scene {
    bsn! {
        Node {
            position_type: PositionType::Absolute,
            left: percent(35),
            top: percent(30),
            width: percent(30),
            padding: UiRect::all(px(24)),
            flex_direction: FlexDirection::Column,
            row_gap: px(12),
        }
        ThemeBackgroundColor(tokens::WINDOW_BG)
    }
}

fn resume(_: On<Activate>, mut next: ResMut<NextState<Pause>>) {
    next.set(Pause::Running);
}

fn start_next_wave(_: On<Activate>, mut next: ResMut<NextState<Phase>>) {
    next.set(Phase::Fighting);
}

fn leave(_: On<Activate>, mut next: ResMut<NextState<Screen>>) {
    next.set(Screen::Main);
}

fn restart(
    _: On<Activate>,
    mut screen: ResMut<NextState<Screen>>,
    mut phase: ResMut<NextState<Phase>>,
) {
    screen.set(Screen::Gameplay);
    phase.set(Phase::Fighting);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        combat::Health,
        player::{Player, PlayerPlugin},
        testing::{playing, run_frames},
    };

    #[test]
    fn the_next_wave_button_resumes_the_fight() {
        let mut app = playing(PlayerPlugin);
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(Phase::Break);
        run_frames(&mut app, 1);
        let button = app.world_mut().spawn_empty().observe(start_next_wave).id();
        app.world_mut().trigger(Activate { entity: button });
        run_frames(&mut app, 1);
        assert_eq!(*app.world().resource::<State<Phase>>(), Phase::Fighting);
    }

    #[test]
    fn restarting_a_lost_run_starts_a_fresh_fight() {
        let mut app = playing(PlayerPlugin);
        let hurt = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        app.world_mut().get_mut::<Health>(hurt).unwrap().current = 0.0;
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(Phase::Lost);
        run_frames(&mut app, 1);

        let button = app.world_mut().spawn_empty().observe(restart).id();
        app.world_mut().trigger(Activate { entity: button });
        run_frames(&mut app, 1);

        assert_eq!(*app.world().resource::<State<Phase>>(), Phase::Fighting);
        let health = app
            .world_mut()
            .query_filtered::<&Health, With<Player>>()
            .single(app.world())
            .unwrap();
        assert_eq!(health.current, health.max);
    }
}
