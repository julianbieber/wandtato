//! The small map in a corner of the screen, which fills in as the player walks through
//! the rooms of a wave.

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use super::{
    Phase, Step,
    arena::{ARENA_SIZE, Level, frame},
    camera::PICTURE,
    levels::open_level,
    maze::Part,
    player::Player,
};
use crate::theme::{ASH, BONE};

const UNITS_PER_PIXEL: f32 = 16.0;
const MARGIN: f32 = 10.0;
const KEPT_CLEAR: f32 = 130.0;
const MARK: f32 = 7.0;

const ROOM: Color = ASH;
const ROOM_ALPHA: f32 = 0.14;
const UNTAKEN: Color = BONE;
const UNTAKEN_ALPHA: f32 = 0.85;
const PLAYER: Color = Color::srgb(0.95, 0.5, 0.36);

/// Shows the map while a wave is being fought, and forgets it with the wave. It is
/// see-through and keeps to a corner the player is not in. Needs the images of a
/// renderer, and a player.
pub struct MapPlugin;

impl Plugin for MapPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Phase::Fighting), unroll.after(open_level))
            .add_systems(
                Update,
                (explore, redraw, mark_player, keep_clear)
                    .chain()
                    .after(Step::Move),
            );
    }
}

#[derive(Component)]
struct Map {
    drawing: Drawing,
    known: Known,
    image: Handle<Image>,
}

#[derive(Component)]
struct Mark;

#[derive(Clone, PartialEq, Debug)]
struct Known {
    here: Option<usize>,
    entered: Vec<bool>,
    openings: Vec<Opening>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Opening {
    rooms: [usize; 2],
    is_taken: bool,
}

impl Known {
    fn nothing_of(level: &Level) -> Self {
        let opening = |rooms| Opening {
            rooms,
            is_taken: false,
        };
        Self {
            here: None,
            entered: vec![false; level.rooms().len()],
            openings: level.openings().map(opening).collect(),
        }
    }

    fn enter(&mut self, room: usize) {
        self.entered[room] = true;
        if let Some(before) = self.here.replace(room) {
            let way = self
                .openings
                .iter_mut()
                .find(|opening| opening.rooms == [before, room] || opening.rooms == [room, before]);
            if let Some(opening) = way {
                opening.is_taken = true;
            }
        }
    }

    fn ink(&self, part: Part) -> Option<(Color, f32)> {
        let room = (ROOM, ROOM_ALPHA);
        match part {
            Part::Room(index) => self.entered[index].then_some(room),
            Part::Opening(index) => {
                let Opening { rooms, is_taken } = self.openings[index];
                let is_known = rooms.iter().any(|room| self.entered[*room]);
                is_known.then_some(if is_taken {
                    room
                } else {
                    (UNTAKEN, UNTAKEN_ALPHA)
                })
            }
        }
    }
}

struct Drawing {
    pixels: Vec<Option<(Part, f32)>>,
}

impl Drawing {
    fn of(level: &Level) -> Self {
        let size = size();
        let pixel = |x: u32, y: u32| {
            let at = UVec2::new(x, y).as_vec2() + 0.5 - size.as_vec2() / 2.0;
            let at = at * Vec2::new(UNITS_PER_PIXEL, -UNITS_PER_PIXEL);
            let share_open = (level.wall_clearance(at) / UNITS_PER_PIXEL + 0.5).clamp(0.0, 1.0);
            let part = level.part_at(at).filter(|_| share_open > 0.0)?;
            Some((part, share_open))
        };
        Self {
            pixels: (0..size.y)
                .flat_map(|y| (0..size.x).map(move |x| (x, y)))
                .map(|(x, y)| pixel(x, y))
                .collect(),
        }
    }

    fn inked(&self, known: &Known) -> Vec<u8> {
        let ink = |pixel: &Option<(Part, f32)>| {
            let (part, share_open) = (*pixel)?;
            let (color, alpha) = known.ink(part)?;
            Some(color.with_alpha(alpha * share_open))
        };
        let pixels = self.pixels.iter();
        pixels
            .map(|pixel| ink(pixel).unwrap_or(ROOM.with_alpha(0.0)))
            .flat_map(|color| color.to_srgba().to_u8_array())
            .collect()
    }
}

fn size() -> UVec2 {
    (ARENA_SIZE / UNITS_PER_PIXEL).as_uvec2()
}

fn unroll(level: Res<Level>, mut images: ResMut<Assets<Image>>, mut commands: Commands) {
    let size = size();
    let drawing = Drawing::of(&level);
    let known = Known::nothing_of(&level);
    let image = images.add(Image::new(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        drawing.inked(&known),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    ));
    commands.spawn((
        DespawnOnExit(Phase::Fighting),
        Map {
            drawing,
            known,
            image: image.clone(),
        },
        ImageNode::new(image),
        Node {
            position_type: PositionType::Absolute,
            top: px(MARGIN),
            right: px(MARGIN),
            width: px(size.x as f32),
            height: px(size.y as f32),
            ..default()
        },
        children![(
            Mark,
            Node {
                position_type: PositionType::Absolute,
                width: px(MARK),
                height: px(MARK),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(PLAYER),
        )],
    ));
}

fn explore(level: Res<Level>, player: Single<&Transform, With<Player>>, mut map: Single<&mut Map>) {
    let Some(Part::Room(room)) = level.part_at(player.translation.truncate()) else {
        return;
    };
    if map.known.here != Some(room) {
        map.known.enter(room);
    }
}

fn redraw(map: Single<&Map, Changed<Map>>, mut images: ResMut<Assets<Image>>) {
    if let Some(mut image) = images.get_mut(&map.image) {
        image.data = Some(map.drawing.inked(&map.known));
    }
}

fn mark_player(player: Single<&Transform, With<Player>>, mut mark: Single<&mut Node, With<Mark>>) {
    let from_corner = ARENA_SIZE / 2.0 + player.translation.truncate() * Vec2::new(1.0, -1.0);
    let at = from_corner / UNITS_PER_PIXEL - MARK / 2.0;
    (mark.left, mark.top) = (px(at.x), px(at.y));
}

fn keep_clear(player: Single<&Transform, With<Player>>, mut map: Single<&mut Node, With<Map>>) {
    let player = player.translation.truncate();
    let picture = frame(player, PICTURE);
    let covered = size().as_vec2() + MARGIN + KEPT_CLEAR;
    let is_high = picture.max.y - player.y < covered.y;
    if is_high && picture.max.x - player.x < covered.x {
        (map.left, map.right) = (px(MARGIN), auto());
    } else if is_high && player.x - picture.min.x < covered.x {
        (map.left, map.right) = (auto(), px(MARGIN));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        player::PlayerPlugin,
        testing::{playing, run_frames},
    };

    const SEED: u64 = 3;
    const ROOMS: usize = 12;

    fn run() -> App {
        let maze = |app: &mut App| {
            app.insert_resource(Level::maze(SEED, ROOMS))
                .init_resource::<Assets<Image>>();
        };
        let mut app = playing((PlayerPlugin, maze, MapPlugin));
        run_frames(&mut app, 1);
        app
    }

    fn put(app: &mut App, at: Vec2) {
        let mut players = app
            .world_mut()
            .query_filtered::<&mut Transform, With<Player>>();
        players.single_mut(app.world_mut()).unwrap().translation = at.extend(0.0);
        run_frames(app, 1);
    }

    fn map(app: &mut App) -> (Known, Vec<u8>) {
        let mut maps = app.world_mut().query::<&Map>();
        let map = maps.single(app.world()).unwrap();
        let (known, image) = (map.known.clone(), map.image.clone());
        let images = app.world().resource::<Assets<Image>>();
        (known, images.get(&image).unwrap().data.clone().unwrap())
    }

    fn alpha(picture: &[u8], at: Vec2) -> u8 {
        let pixel = ARENA_SIZE / 2.0 + at * Vec2::new(1.0, -1.0);
        let UVec2 { x, y } = (pixel / UNITS_PER_PIXEL).as_uvec2();
        picture[4 * (y * size().x + x) as usize + 3]
    }

    fn middle_of_opening(level: &Level, index: usize) -> Vec2 {
        let size = size();
        (0..size.x * size.y)
            .map(|pixel| UVec2::new(pixel % size.x, pixel / size.x).as_vec2() + 0.5)
            .map(|pixel| (pixel * UNITS_PER_PIXEL - ARENA_SIZE / 2.0) * Vec2::new(1.0, -1.0))
            .filter(|at| level.part_at(*at) == Some(Part::Opening(index)))
            .max_by(|a, b| level.clearance(*a).total_cmp(&level.clearance(*b)))
            .unwrap()
    }

    fn three_rooms_in_a_row(level: &Level) -> [usize; 3] {
        let first = level.rooms().iter().position(|room| room.is_start).unwrap();
        let beside = |room: usize| {
            level.openings().filter_map(move |rooms| match rooms {
                [a, b] if a == room => Some(b),
                [a, b] if b == room => Some(a),
                _ => None,
            })
        };
        beside(first)
            .flat_map(|second| beside(second).map(move |third| [first, second, third]))
            .find(|[first, _, third]| first != third)
            .unwrap()
    }

    #[test]
    fn after_three_rooms_the_map_shows_those_and_the_openings_that_lead_on() {
        let mut app = run();
        let level = Level::maze(SEED, ROOMS);
        let walked = three_rooms_in_a_row(&level);
        for room in walked {
            put(&mut app, level.rooms()[room].deepest);
        }
        let (_, picture) = map(&mut app);
        for (index, room) in level.rooms().iter().enumerate() {
            let is_shown = alpha(&picture, room.deepest) > 0;
            assert_eq!(is_shown, walked.contains(&index), "room {index}");
        }
        for (index, rooms) in level.openings().enumerate() {
            let alpha = alpha(&picture, middle_of_opening(&level, index));
            let was_taken = walked
                .windows(2)
                .any(|step| rooms.contains(&step[0]) && rooms.contains(&step[1]));
            let leads_on = rooms.iter().any(|room| walked.contains(room));
            let expected = match (was_taken, leads_on) {
                (true, _) => ROOM_ALPHA,
                (false, true) => UNTAKEN_ALPHA,
                (false, false) => 0.0,
            };
            assert!(
                (f32::from(alpha) / 255.0 - expected).abs() < 0.01,
                "opening {index} of {rooms:?}: {alpha}"
            );
        }
    }

    #[test]
    fn looking_into_a_room_from_its_opening_does_not_enter_it() {
        let mut app = run();
        let level = Level::maze(SEED, ROOMS);
        let [first, second, _] = three_rooms_in_a_row(&level);
        let between = level
            .openings()
            .position(|rooms| rooms.contains(&first) && rooms.contains(&second))
            .unwrap();
        let (before, _) = map(&mut app);
        put(&mut app, middle_of_opening(&level, between));
        put(&mut app, level.rooms()[first].deepest);
        assert_eq!(map(&mut app).0, before);
    }

    #[test]
    fn another_wave_starts_with_an_empty_map() {
        let mut app = run();
        let level = Level::maze(SEED, ROOMS);
        let (before, _) = map(&mut app);
        for room in three_rooms_in_a_row(&level) {
            put(&mut app, level.rooms()[room].deepest);
        }
        for phase in [Phase::Break, Phase::Fighting] {
            put(&mut app, Vec2::ZERO);
            app.world_mut()
                .resource_mut::<NextState<Phase>>()
                .set(phase);
            app.update();
        }
        run_frames(&mut app, 1);
        assert_eq!(map(&mut app).0, before);
    }

    #[test]
    fn the_map_is_never_near_the_player() {
        let mut app = run();
        let corner = ARENA_SIZE / 2.0 - 20.0;
        let places = [
            corner,
            Vec2::new(-corner.x, corner.y),
            Vec2::new(corner.x, corner.y - 150.0),
            Vec2::new(200.0 - corner.x, corner.y - 100.0),
        ];
        for at in places {
            put(&mut app, at);
            let mut maps = app.world_mut().query_filtered::<&Node, With<Map>>();
            let node = maps.single(app.world()).unwrap();
            let is_left = node.left != auto();
            assert_eq!(is_left, at.x > 0.0, "player at {at}");
        }
    }
}
