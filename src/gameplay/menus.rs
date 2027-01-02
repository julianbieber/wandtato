//! The panels shown over a run that is paused or over, and what menus share.

use bevy::{
    feathers::{
        theme::{ThemeBackgroundColor, ThemeBorderColor, ThemedText},
        tokens,
    },
    prelude::*,
    ui_widgets::Activate,
};

use super::{Pause, Phase, boss::BossKilled, tally::summary};
use crate::{
    screens::Screen,
    theme::{button, heading},
};

/// How high the title of a panel is, in pixels.
pub const TITLE_SIZE: f32 = 24.0;

pub struct MenusPlugin;

impl Plugin for MenusPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Pause::Paused), show_pause)
            .add_systems(OnEnter(Phase::Won), show_won)
            .add_systems(OnEnter(Phase::Lost), show_lost);
    }
}

fn show_pause(mut commands: Commands) {
    commands.spawn_scene(bsn! {
        DespawnOnExit<Pause>(Pause::Paused)
        @panel(30.0)
        Children [
            @heading("Paused", TITLE_SIZE)
            --
            @button(bsn_list! { Text("Resume") ThemedText })
            on(resume)
            --
            @button(bsn_list! { Text("Leave run") ThemedText })
            on(leave)
        ]
    });
}

fn show_won(boss_killed: Res<BossKilled>, mut commands: Commands) {
    commands.spawn_scene(run_over(Phase::Won, won_title(*boss_killed)));
}

fn won_title(boss_killed: BossKilled) -> &'static str {
    if boss_killed.0 {
        "You killed the boss"
    } else {
        "You survived every wave"
    }
}

fn show_lost(mut commands: Commands) {
    commands.spawn_scene(run_over(Phase::Lost, "You died"));
}

fn run_over(phase: Phase, title: &'static str) -> impl Scene {
    bsn! {
        DespawnOnExit<Phase>({phase})
        @panel(60.0)
        Children [
            @heading(title, TITLE_SIZE)
            --
            @summary()
            --
            @button(bsn_list! { Text("Try again") ThemedText })
            on(restart)
            --
            @button(bsn_list! { Text("Main menu") ThemedText })
            on(leave)
        ]
    }
}

/// The box a menu sits in, centred and `width` percent of the window wide.
pub fn panel(width: f32) -> impl Scene {
    bsn! {
        Node {
            position_type: PositionType::Absolute,
            left: percent((100.0 - width) / 2.0),
            top: percent(50),
            width: percent(width),
            padding: UiRect::all(px(23)),
            border: UiRect::all(px(1)),
            flex_direction: FlexDirection::Column,
            row_gap: px(12),
        }
        UiTransform { translation: Val2::percent(0.0, -50.0) }
        ThemeBackgroundColor(tokens::WINDOW_BG)
        ThemeBorderColor(tokens::DIALOG_BORDER)
    }
}

fn resume(_: On<Activate>, mut next: ResMut<NextState<Pause>>) {
    next.set(Pause::Running);
}

/// Ends the run and goes to the main menu.
pub fn leave(_: On<Activate>, mut next: ResMut<NextState<Screen>>) {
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
    fn killing_the_boss_and_surviving_him_are_told_apart() {
        assert_eq!(won_title(BossKilled(true)), "You killed the boss");
        assert_eq!(won_title(BossKilled(false)), "You survived every wave");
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
