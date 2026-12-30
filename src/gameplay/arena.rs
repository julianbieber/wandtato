//! The bounded field a run is played on.

use bevy::prelude::*;

use crate::screens::Screen;

/// Width and height of the arena, which is centred on the world origin.
pub const ARENA_SIZE: Vec2 = Vec2::new(1200.0, 640.0);

const WALL: f32 = 6.0;

pub struct ArenaPlugin;

impl Plugin for ArenaPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Gameplay), spawn_arena);
    }
}

/// The point nearest to `position` at which a body of `radius` is wholly inside the
/// arena.
pub fn clamp_to_arena(position: Vec2, radius: f32) -> Vec2 {
    let limit = ARENA_SIZE / 2.0 - Vec2::splat(radius);
    position.clamp(-limit, limit)
}

fn spawn_arena(mut commands: Commands) {
    commands.spawn((
        DespawnOnExit(Screen::Gameplay),
        Sprite::from_color(
            Color::srgb(0.45, 0.45, 0.55),
            ARENA_SIZE + Vec2::splat(2.0 * WALL),
        ),
        Transform::from_xyz(0.0, 0.0, -11.0),
    ));
    commands.spawn((
        DespawnOnExit(Screen::Gameplay),
        Sprite::from_color(Color::srgb(0.12, 0.13, 0.17), ARENA_SIZE),
        Transform::from_xyz(0.0, 0.0, -10.0),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_stops_with_its_edge_on_the_wall() {
        assert_eq!(
            clamp_to_arena(Vec2::new(10_000.0, -10_000.0), 10.0),
            Vec2::new(590.0, -310.0)
        );
    }

    #[test]
    fn a_position_inside_is_unchanged() {
        let inside = Vec2::new(12.0, -34.0);
        assert_eq!(clamp_to_arena(inside, 10.0), inside);
    }
}
