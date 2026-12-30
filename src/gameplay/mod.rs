//! A run of the game, from entering `Screen::Gameplay` until leaving it. Everything
//! a run spawns is gone once the screen is left.

mod arena;
mod player;

use bevy::prelude::*;

use crate::{
    escape::{EscapeLayer, EscapePressed},
    screens::Screen,
};

/// Runs the game while `Screen::Gameplay` is active. Needs the screen state, and
/// `EscapePlugin` for Escape to leave.
pub struct GameplayPlugin;

impl Plugin for GameplayPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((arena::ArenaPlugin, player::PlayerPlugin))
            .add_systems(OnEnter(Screen::Gameplay), listen_for_escape);
    }
}

fn listen_for_escape(mut commands: Commands) {
    commands
        .spawn((DespawnOnExit(Screen::Gameplay), EscapeLayer))
        .observe(
            |_: On<EscapePressed>, mut next: ResMut<NextState<Screen>>| {
                next.set(Screen::Main);
            },
        );
}
