//! What the player sees of the level, and how far around them the fight reaches.

use bevy::prelude::*;

use super::{Step, arena::frame, player::Player};

/// The least a window shows of the world.
pub const PICTURE: Vec2 = Vec2::new(1280.0, 720.0);

const OUT_OF_SIGHT: f32 = 100.0;
const CATCH_UP_RATE: f32 = 8.0;

/// Makes the one 2d camera follow the player. A run starts with the player in the
/// picture.
pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(show_player)
            .add_systems(Update, follow_player.after(Step::Move));
    }
}

/// The part of the world that is fought over while the player is at `player`: what they
/// can see and a little more. Parts of it may be outside the level. Does not depend on
/// the window or the camera.
pub fn battlefield(player: Vec2) -> Rect {
    frame(player, PICTURE).inflate(OUT_OF_SIGHT)
}

type CameraBody<'w> = (&'w mut Transform, &'w Projection);

fn show_player(
    added: On<Add<Player>>,
    players: Query<&Transform, Without<Camera2d>>,
    camera: Single<CameraBody, With<Camera2d>>,
) {
    if let Ok(player) = players.get(added.entity) {
        let (mut camera, projection) = camera.into_inner();
        look_at(player.translation.truncate(), &mut camera, projection);
    }
}

fn follow_player(
    time: Res<Time>,
    player: Single<&Transform, (With<Player>, Without<Camera2d>)>,
    camera: Single<CameraBody, With<Camera2d>>,
) {
    let (mut camera, projection) = camera.into_inner();
    let target = frame(player.translation.truncate(), shown(projection)).center();
    let mut at = camera.translation.truncate();
    at.smooth_nudge(&target, CATCH_UP_RATE, time.delta_secs());
    look_at(at, &mut camera, projection);
}

fn look_at(at: Vec2, camera: &mut Transform, projection: &Projection) {
    let center = frame(at, shown(projection)).center();
    camera.translation = center.extend(camera.translation.z);
}

fn shown(projection: &Projection) -> Vec2 {
    match projection {
        Projection::Orthographic(projection) => projection.area.size(),
        _ => PICTURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        gameplay::{
            arena::clamp_to_arena,
            player::PlayerPlugin,
            testing::{playing, run_frames},
        },
        screens::Screen,
    };

    fn filmed() -> App {
        let film = |app: &mut App| {
            app.world_mut().spawn((
                Camera2d,
                Projection::Orthographic(OrthographicProjection {
                    area: Rect::from_center_size(Vec2::ZERO, PICTURE),
                    ..OrthographicProjection::default_2d()
                }),
            ));
        };
        playing((film, CameraPlugin, PlayerPlugin))
    }

    fn place<C: Component>(app: &mut App) -> Vec2 {
        app.world_mut()
            .query_filtered::<&Transform, With<C>>()
            .single(app.world())
            .unwrap()
            .translation
            .truncate()
    }

    fn put_player_at(app: &mut App, position: Vec2) {
        app.world_mut()
            .query_filtered::<&mut Transform, With<Player>>()
            .single_mut(app.world_mut())
            .unwrap()
            .translation = position.extend(0.0);
    }

    #[test]
    fn the_camera_glides_to_the_player_and_never_overshoots() {
        let mut app = filmed();
        let goal = Vec2::new(200.0, 100.0);
        put_player_at(&mut app, goal);
        let mut left = goal.length();
        for _ in 0..5 {
            run_frames(&mut app, 1);
            let now = place::<Camera2d>(&mut app).distance(goal);
            assert!(now > 0.0 && now < left, "{now} left of {left}");
            left = now;
        }
        run_frames(&mut app, 20);
        assert!(place::<Camera2d>(&mut app).distance(goal) < 0.1);
    }

    #[test]
    fn the_camera_stops_at_the_bank_while_the_player_walks_on_to_it() {
        let mut app = filmed();
        let corner = clamp_to_arena(Vec2::splat(1e6), 16.0);
        put_player_at(&mut app, corner);
        run_frames(&mut app, 50);
        let camera = place::<Camera2d>(&mut app);
        assert!(camera.abs_diff_eq(frame(corner, PICTURE).center(), 0.1));
        assert!(camera.x < corner.x - 500.0);
    }

    #[test]
    fn another_try_begins_with_the_player_in_the_middle_of_the_picture() {
        let mut app = filmed();
        put_player_at(&mut app, Vec2::new(900.0, 400.0));
        run_frames(&mut app, 50);
        app.world_mut()
            .resource_mut::<NextState<Screen>>()
            .set(Screen::Gameplay);
        run_frames(&mut app, 1);
        assert_eq!(place::<Camera2d>(&mut app), place::<Player>(&mut app));
    }

    #[test]
    fn the_battlefield_holds_all_the_player_can_see_while_the_camera_trails_behind() {
        let mut app = filmed();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyD);
        for _ in 0..100 {
            run_frames(&mut app, 1);
            let seen = Rect::from_center_size(place::<Camera2d>(&mut app), PICTURE);
            let battlefield = battlefield(place::<Player>(&mut app));
            assert_eq!(battlefield.union(seen), battlefield);
        }
    }
}
