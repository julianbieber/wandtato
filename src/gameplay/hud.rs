//! The strip above the arena on which other modules show the state of the run.

use bevy::prelude::*;

use crate::screens::Screen;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Gameplay), spawn_hud);
    }
}

/// The strip itself, a row that lasts as long as the run. Observe its `Add` to put a
/// readout on it as a child.
#[derive(Component)]
pub struct Hud;

fn spawn_hud(mut commands: Commands) {
    commands.spawn((
        DespawnOnExit(Screen::Gameplay),
        Hud,
        Node {
            width: percent(100),
            padding: px(8).all(),
            justify_content: JustifyContent::Center,
            column_gap: px(32),
            ..default()
        },
    ));
}
