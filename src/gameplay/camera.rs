//! What the player sees of the level, and how far around them the fight reaches.

use bevy::{
    camera::{CameraOutputMode, Viewport},
    prelude::*,
    window::PrimaryWindow,
};

use super::{Phase, Step, arena::frame, levels::open_level, player::Player};

/// The least a window shows of the world.
pub const PICTURE: Vec2 = Vec2::new(1280.0, 720.0);

/// The most a window shows of the world. Little enough that nobody sees anything appear
/// on the edge of a [`battlefield`].
pub const LARGEST_PICTURE: Vec2 = Vec2::new(1360.0, 800.0);

const OUT_OF_SIGHT: f32 = 100.0;
const CATCH_UP_RATE: f32 = 8.0;

/// Makes the one 2d camera follow the player. A wave starts with the player in the
/// picture. Whatever is shown, menus included, keeps to the middle of a window that is
/// too wide or too tall for [`LARGEST_PICTURE`], and the rest of the window is black.
/// The UI shrinks with a picture that has less than one logical pixel to a unit.
pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Phase::Fighting), show_player.after(open_level))
            .add_systems(Update, (fit_window, follow_player.after(Step::Move)));
    }
}

/// The part of the world that is fought over while the player is at `player`: what they
/// can see and a little more. Parts of it may be outside the level. Does not depend on
/// the window or the camera.
pub fn battlefield(player: Vec2) -> Rect {
    frame(player, PICTURE).inflate(OUT_OF_SIGHT)
}

fn fit_window(
    window: Single<&Window, With<PrimaryWindow>>,
    mut camera: Single<&mut Camera, With<Camera2d>>,
    mut ui_scale: ResMut<UiScale>,
) {
    let place = |viewport: &Viewport| (viewport.physical_position, viewport.physical_size);
    let viewport = used_part(window.physical_size());
    if camera.viewport.as_ref().map(place) != viewport.as_ref().map(place) {
        camera.viewport = viewport;
        camera.output_mode = CameraOutputMode::Write {
            blend_state: None,
            clear_color: ClearColorConfig::Custom(Color::BLACK),
        };
    }
    let scale = readable_scale(window.size());
    if ui_scale.0 != scale {
        ui_scale.0 = scale;
    }
}

fn readable_scale(window: Vec2) -> f32 {
    let pixels_per_unit = (window / PICTURE).min_element();
    if pixels_per_unit > 0.0 {
        pixels_per_unit.min(1.0)
    } else {
        1.0
    }
}

fn used_part(window: UVec2) -> Option<Viewport> {
    if window.min_element() == 0 {
        return None;
    }
    let pixels_per_unit = (window.as_vec2() / PICTURE).min_element();
    let largest = (LARGEST_PICTURE * pixels_per_unit).round().as_uvec2();
    let physical_size = window.min(largest.max(UVec2::ONE));
    Some(Viewport {
        physical_position: (window - physical_size) / 2,
        physical_size,
        ..default()
    })
}

type CameraBody<'w> = (&'w mut Transform, &'w Projection);

fn show_player(
    player: Single<&Transform, (With<Player>, Without<Camera2d>)>,
    camera: Single<CameraBody, With<Camera2d>>,
) {
    let (mut camera, projection) = camera.into_inner();
    look_at(player.translation.truncate(), &mut camera, projection);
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
            arena::Level,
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

    fn units_shown(window: UVec2) -> Vec2 {
        let size = used_part(window).unwrap().physical_size.as_vec2();
        size / (size / PICTURE).min_element()
    }

    #[test]
    fn no_window_shows_less_than_the_picture_or_more_than_the_largest() {
        for (x, y) in [
            (1280, 720),
            (3440, 1440),
            (5120, 1440),
            (900, 900),
            (390, 844),
            (7, 2000),
        ] {
            let shown = units_shown(UVec2::new(x, y));
            assert!(shown.cmpge(PICTURE - 0.01).all(), "{shown} in {x} by {y}");
            let rounding = 1.0 + 1300.0 / x.min(y) as f32;
            assert!(
                shown.cmple(LARGEST_PICTURE + rounding).all(),
                "{shown} in {x} by {y}"
            );
        }
    }

    #[test]
    fn a_window_of_an_ordinary_shape_is_filled_and_a_wide_one_only_in_its_middle() {
        for window in [UVec2::new(1920, 1080), UVec2::new(1280, 800)] {
            assert_eq!(used_part(window).unwrap().physical_size, window);
        }
        let used = used_part(UVec2::new(3440, 1440)).unwrap();
        assert_eq!(used.physical_size, UVec2::new(2720, 1440));
        assert_eq!(used.physical_position, UVec2::new(360, 0));
    }

    #[test]
    fn the_ui_shrinks_with_a_small_picture_and_does_not_grow_with_a_large_one() {
        for (window, scale) in [
            (Vec2::new(640.0, 1280.0), 0.5),
            (Vec2::new(1280.0, 360.0), 0.5),
            (PICTURE, 1.0),
            (Vec2::new(3440.0, 1440.0), 1.0),
            (Vec2::ZERO, 1.0),
        ] {
            assert_eq!(readable_scale(window), scale, "{window}");
        }
    }

    #[test]
    fn a_minimised_window_shows_nothing_and_harms_nothing() {
        assert!(used_part(UVec2::ZERO).is_none());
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
        let corner = Level::default().clamp(Vec2::splat(1e6), 16.0);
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
            .resource_mut::<NextState<Phase>>()
            .set(Phase::Lost);
        run_frames(&mut app, 1);
        app.world_mut()
            .resource_mut::<NextState<Screen>>()
            .set(Screen::Gameplay);
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(Phase::Fighting);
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
