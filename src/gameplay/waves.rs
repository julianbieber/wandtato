//! When, where and how strong enemies arrive.

use std::time::Duration;

use bevy::prelude::*;

use super::{
    Step,
    arena::ARENA_SIZE,
    enemy::{Enemy, enemy},
    player::Player,
};
use crate::screens::Screen;

const SPAWN_INTERVAL: Duration = Duration::from_millis(900);
const SAFE_DISTANCE: f32 = 200.0;
const HEALTH: f32 = 20.0;
const GRUNT: Enemy = Enemy {
    speed: 90.0,
    damage: 10.0,
};

pub struct WavesPlugin;

impl Plugin for WavesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Gameplay), start_arrivals)
            .add_systems(Update, send_enemies.in_set(Step::Move));
    }
}

#[derive(Resource)]
struct Arrivals {
    interval: Timer,
    sent: u32,
}

fn start_arrivals(mut commands: Commands) {
    commands.insert_resource(Arrivals {
        interval: Timer::new(SPAWN_INTERVAL, TimerMode::Repeating),
        sent: 0,
    });
}

fn send_enemies(
    time: Res<Time>,
    player: Single<&Transform, With<Player>>,
    mut arrivals: ResMut<Arrivals>,
    mut commands: Commands,
) {
    arrivals.interval.tick(time.delta());
    for _ in 0..arrivals.interval.times_finished_this_tick() {
        let position = arrival_point(arrivals.sent, player.translation.truncate());
        arrivals.sent += 1;
        commands.spawn(enemy(GRUNT, HEALTH, position));
    }
}

fn arrival_point(index: u32, player: Vec2) -> Vec2 {
    const GOLDEN: f32 = 0.618_034;
    let point = edge_point((index as f32 * GOLDEN).fract());
    if point.distance(player) < SAFE_DISTANCE {
        -point
    } else {
        point
    }
}

fn edge_point(fraction: f32) -> Vec2 {
    let Vec2 { x: w, y: h } = ARENA_SIZE;
    let along = fraction * 2.0 * (w + h);
    let corner = ARENA_SIZE / 2.0;
    if along < w {
        Vec2::new(along - corner.x, corner.y)
    } else if along < w + h {
        Vec2::new(corner.x, corner.y - (along - w))
    } else if along < 2.0 * w + h {
        Vec2::new(corner.x - (along - w - h), -corner.y)
    } else {
        Vec2::new(-corner.x, (along - 2.0 * w - h) - corner.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        player::PlayerPlugin,
        testing::{FRAME, count, playing, run_frames},
    };

    #[test]
    fn enemies_keep_arriving() {
        let mut app = playing((PlayerPlugin, WavesPlugin));
        let frames = (3.0 * SPAWN_INTERVAL.as_secs_f32() / FRAME).ceil() as usize;
        run_frames(&mut app, frames + 1);
        assert_eq!(count::<Enemy>(&mut app), 3);
    }

    #[test]
    fn arrivals_are_on_the_edge_and_away_from_the_player() {
        let half = ARENA_SIZE / 2.0;
        for player in [Vec2::ZERO, half, -half, Vec2::new(half.x, 0.0)] {
            for index in 0..200 {
                let point = arrival_point(index, player);
                let on_edge =
                    (point.x.abs() - half.x).abs() < 0.01 || (point.y.abs() - half.y).abs() < 0.01;
                assert!(on_edge, "{point} is not on the edge");
                assert!(point.distance(player) >= SAFE_DISTANCE);
            }
        }
    }
}
