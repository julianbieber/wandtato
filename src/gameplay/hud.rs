//! The strip above the arena on which other modules show the state of the run.

use bevy::prelude::*;

use crate::{
    screens::Screen,
    theme::{BONE, OLD_GOLD},
};

const SIZE: f32 = 22.0;

/// Puts the readouts on the screen for as long as a run lasts, without text: what
/// each one says is up to the module that knows it.
pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Gameplay), spawn_hud);
    }
}

#[derive(Component)]
#[require(Text)]
pub struct WaveReadout;

#[derive(Component)]
#[require(Text)]
pub struct HealthReadout;

#[derive(Component)]
#[require(Text)]
pub struct GoldReadout;

fn spawn_hud(mut commands: Commands) {
    commands.spawn((
        DespawnOnExit(Screen::Gameplay),
        Node {
            width: percent(100),
            padding: px(8).all(),
            justify_content: JustifyContent::Center,
            column_gap: px(32),
            ..default()
        },
        children![
            (WaveReadout, inked(BONE)),
            (HealthReadout, inked(BONE)),
            (GoldReadout, inked(OLD_GOLD)),
        ],
    ));
}

fn inked(color: Color) -> impl Bundle {
    (TextFont::from_font_size(SIZE), TextColor(color))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        combat::CombatPlugin,
        gold::GoldPlugin,
        player::PlayerPlugin,
        testing::{playing, run_frames},
        waves::WavesPlugin,
    };

    #[test]
    fn the_readouts_stand_in_the_order_wave_health_gold() {
        let mut app = playing((
            CombatPlugin,
            GoldPlugin,
            PlayerPlugin,
            WavesPlugin,
            HudPlugin,
        ));
        run_frames(&mut app, 1);
        let strip = app
            .world_mut()
            .query_filtered::<&ChildOf, With<WaveReadout>>()
            .single(app.world())
            .unwrap()
            .parent();
        let first_words: Vec<&str> = app
            .world()
            .get::<Children>(strip)
            .unwrap()
            .iter()
            .map(|readout| &app.world().get::<Text>(readout).unwrap().0)
            .filter_map(|text| text.split(' ').next())
            .collect();
        assert_eq!(first_words, ["Wave", "Health", "Gold"]);
    }
}
