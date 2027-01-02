//! The level a run is played in: which places are inside it, what its walls and
//! obstacles stop, and the land it is made of. Everything that asks about the level's
//! shape asks here.

use std::f32::consts::{SQRT_2, TAU};

use bevy::{
    asset::{AssetPath, RenderAssetUsages, embedded_asset, embedded_path},
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
    sprite_render::Material2d,
    time::Real,
};

use super::{
    Phase,
    levels::open_level,
    light::{Lights, LitMaterial, REACHES, lit_material},
    maze::{Maze, Part, Room, WIDEST_BODY},
    meadow::{Meadow, sow},
    obstacle::{Obstacle, scatter},
};
use crate::screens::Screen;

pub const ARENA_SIZE: Vec2 = Vec2::new(3600.0, 1920.0);
const ROOM_OF_THE_BOSS: Vec2 = Vec2::new(2400.0, 1500.0);
const VISIBLE_BANK: f32 = 40.0;

const LONGEST_STEP: f32 = 12.0;
const SHORTEST_STEP: f32 = 2.0;
const SLACK: f32 = 0.1;

const LIT_ROCK: f32 = 24.0;
const SHORTEST_STEP_OF_LIGHT: f32 = 6.0;

const GROUND_Z: f32 = -10.0;
const TILE: f32 = 896.0;
const TILE_TEXEL: f32 = 2.0;
const RIM_TEXEL: f32 = 4.0;
const STEEPEST: f32 = 2.0;

const BANK_WIDTH: f32 = 22.0;
const BANK_HEIGHT: f32 = 26.0;
const FOOT: f32 = 7.0;
const SLABS: f32 = 20.0;
const CREST: f32 = 34.0;
const ABYSS: f32 = 72.0;
const DARKER_INSIDE_ROCK: f32 = 0.6;

const EARTH: Srgba = Srgba::rgb(0.29, 0.23, 0.18);
const LOAM: Srgba = Srgba::rgb(0.37, 0.31, 0.25);
const STONE: Srgba = Srgba::rgb(0.41, 0.41, 0.42);
const BANK: Srgba = Srgba::rgb(0.52, 0.47, 0.42);

/// Lays the ground of every wave. Needs a renderer and [`LightPlugin`].
///
/// [`LightPlugin`]: super::light::LightPlugin
pub struct ArenaPlugin;

impl Plugin for ArenaPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "ground.wesl");
        app.add_plugins((lit_material::<Ground>, lay_ground));
    }
}

/// The shape of the level that is played. The default is one open field without walls
/// and obstacles.
#[derive(Resource, Default)]
pub struct Level {
    maze: Option<Maze>,
    obstacles: Vec<Obstacle>,
    meadows: Vec<Meadow>,
}

impl Level {
    /// The maze of `rooms` rooms that belongs to `seed`, with obstacles and dead grass in
    /// some of them. The largest body has room at the start, around each room's deepest
    /// place, and on every side of an obstacle. For 6 to 24 rooms.
    pub fn maze(seed: u64, rooms: usize) -> Self {
        let mut level = Self {
            maze: Some(Maze::new(seed, ARENA_SIZE, ABYSS, rooms)),
            ..default()
        };
        let deepest: Vec<Vec2> = level.rooms().iter().map(|room| room.deepest).collect();
        level.obstacles = scatter(seed, ARENA_SIZE, &deepest, |at| level.wall_clearance(at));
        level.sow_grass(seed);
        level
    }

    /// One wide room around the origin with nothing in it but dead grass, for the fight
    /// against the boss. It looks a little different for every `seed`.
    pub fn for_boss(seed: u64) -> Self {
        let mut level = Self {
            maze: Some(Maze::single_room(seed, ARENA_SIZE, ABYSS, ROOM_OF_THE_BOSS)),
            ..default()
        };
        level.sow_grass(seed);
        level
    }

    fn sow_grass(&mut self, seed: u64) {
        self.meadows = sow(seed, ARENA_SIZE, |at| self.has_room(at, WIDEST_BODY));
    }

    pub fn meadows(&self) -> &[Meadow] {
        &self.meadows
    }

    #[cfg(test)]
    pub fn with_obstacles(obstacles: Vec<Obstacle>) -> Self {
        Self {
            obstacles,
            ..default()
        }
    }

    pub fn obstacles(&self) -> &[Obstacle] {
        &self.obstacles
    }

    #[cfg(test)]
    pub fn with_maze(seed: u64) -> Self {
        Self::maze(seed, 24)
    }

    /// The rooms of a maze. The open field has none.
    pub fn rooms(&self) -> &[Room] {
        self.maze.as_ref().map_or(&[], Maze::rooms)
    }

    /// The rooms that each opening of a maze joins, by their index in [`Level::rooms`].
    /// No two openings join the same two. The open field has none.
    pub fn openings(&self) -> impl Iterator<Item = [usize; 2]> {
        self.maze.iter().flat_map(Maze::openings)
    }

    /// Which of [`Level::rooms`] or [`Level::openings`] an open place belongs to. Of a
    /// place inside the rock it names whichever part is there. `None` beyond the rooms,
    /// and everywhere in the open field.
    pub fn part_at(&self, at: Vec2) -> Option<Part> {
        self.maze.as_ref()?.part_at(at)
    }

    #[cfg(test)]
    pub fn with_a_wall_from_100_to_160_open_around_y_250() -> Self {
        let open = |at: Vec2| {
            let beside_the_wall = (at.x - 130.0).abs() - 30.0;
            beside_the_wall.max(65.0 - (at.y - 250.0).abs())
        };
        Self {
            maze: Some(Maze::shaped(open, ARENA_SIZE, ABYSS)),
            ..default()
        }
    }

    /// How far `at` is from the nearest wall or obstacle. Negative inside one.
    pub fn clearance(&self, at: Vec2) -> f32 {
        let obstacles = self.obstacles.iter();
        obstacles
            .map(|obstacle| obstacle.clearance(at))
            .fold(self.wall_clearance(at), f32::min)
    }

    /// How far `at` is from the nearest wall, whatever obstacles are there. Negative inside
    /// a wall.
    pub fn wall_clearance(&self, at: Vec2) -> f32 {
        let to_edge = -beyond_edge(at);
        match &self.maze {
            Some(maze) => maze.clearance(at).min(to_edge),
            None => to_edge,
        }
    }

    /// The point nearest to `position` at which a body of `radius` is wholly inside the
    /// level and outside its walls and obstacles. For a body on the move [`Level::walk`] is
    /// the one to ask: the nearest point may be on the other side of a wall.
    pub fn clamp(&self, position: Vec2, radius: f32) -> Vec2 {
        let limit = ARENA_SIZE / 2.0 - Vec2::splat(radius);
        let position = position.clamp(-limit, limit);
        let position = match &self.maze {
            Some(maze) if maze.clearance(position) < radius - SLACK => {
                maze.nearest_open(position, radius)
            }
            _ => position,
        };
        let mut obstacles = self.obstacles.iter();
        obstacles
            .find(|obstacle| obstacle.clearance(position) < radius - SLACK)
            .map_or(position, |obstacle| obstacle.push_out(position, radius))
    }

    /// Whether a body of `radius` at `position` is wholly inside the level and outside
    /// its walls and obstacles.
    pub fn has_room(&self, position: Vec2, radius: f32) -> bool {
        self.clearance(position) >= radius - SLACK
    }

    /// Where a body of `radius` that is at `from` gets on its way to `to`. It slides
    /// along the walls and obstacles it meets and never comes through one, however far
    /// `to` is.
    pub fn walk(&self, from: Vec2, to: Vec2, radius: f32) -> Vec2 {
        let steps = (from.distance(to) / LONGEST_STEP).ceil().max(1.0);
        let step = (to - from) / steps;
        (0..steps as usize).fold(from, |at, _| self.clamp(at + step, radius))
    }

    /// The first place inside a wall or an obstacle on the straight line from `from` to
    /// `to`, or `None` if the line is free.
    pub fn wall_between(&self, from: Vec2, to: Vec2) -> Option<Vec2> {
        self.block_between(from, to, 0.0)
    }

    /// Whether a body of `radius` can go straight from `from` to `to`.
    pub fn has_free_line(&self, from: Vec2, to: Vec2, radius: f32) -> bool {
        self.block_between(from, to, radius).is_none()
    }

    /// How far light gets from `from` in `direction`, or `None` if no wall stops it within
    /// `farthest`. Obstacles let it pass. It lights the face of the wall that stops it and
    /// never comes out on the other side. `direction` has a length of one.
    pub fn light_end(&self, from: Vec2, direction: Vec2, farthest: f32) -> Option<f32> {
        let mut walked = 0.0;
        let mut clearance = self.wall_clearance(from);
        while clearance > 0.0 {
            walked += clearance.max(SHORTEST_STEP_OF_LIGHT);
            if walked >= farthest {
                return None;
            }
            clearance = self.wall_clearance(from + direction * walked);
        }
        while clearance > -LIT_ROCK {
            let next = self.wall_clearance(from + direction * (walked + SHORTEST_STEP_OF_LIGHT));
            if next >= clearance {
                break;
            }
            let share_lit = (clearance + LIT_ROCK) / (clearance - next);
            walked += SHORTEST_STEP_OF_LIGHT * share_lit.min(1.0);
            clearance = next;
        }
        Some(walked)
    }

    /// The nearest to `from` of those `targets` a body of `radius` can go straight to.
    pub fn nearest_in_sight(
        &self,
        from: Vec2,
        targets: impl Iterator<Item = Vec2>,
        radius: f32,
    ) -> Option<Vec2> {
        let mut targets: Vec<Vec2> = targets.collect();
        targets.sort_by(|a, b| {
            from.distance_squared(*a)
                .total_cmp(&from.distance_squared(*b))
        });
        targets
            .into_iter()
            .find(|target| self.has_free_line(from, *target, radius))
    }

    fn block_between(&self, from: Vec2, to: Vec2, radius: f32) -> Option<Vec2> {
        let length = from.distance(to);
        let direction = (to - from).normalize_or_zero();
        let mut clearance = self.clearance(from);
        let mut walked = 0.0;
        while walked < length {
            walked = length.min(walked + (clearance - radius).max(SHORTEST_STEP));
            let at = from + direction * walked;
            let next = self.clearance(at);
            if next < radius - SLACK && next < clearance {
                return Some(at);
            }
            clearance = next;
        }
        None
    }
}

/// What a picture of `size` shows of the level when it is centred as near to `around`
/// as it can be without showing what lies beyond the bank. A picture too large for the
/// level is centred on it.
pub fn frame(around: Vec2, size: Vec2) -> Rect {
    let limit = (ARENA_SIZE / 2.0 + VISIBLE_BANK - size / 2.0).max(Vec2::ZERO);
    Rect::from_center_size(around.clamp(-limit, limit), size)
}

fn lay_ground(app: &mut App) {
    app.add_systems(OnEnter(Screen::Gameplay), draw_earth)
        .add_systems(OnEnter(Phase::Fighting), lay_level.after(open_level));
}

#[derive(Resource)]
struct Earth {
    slopes: Handle<Image>,
    colors: Handle<Image>,
}

#[derive(Component)]
struct Laid;

fn draw_earth(
    time: Res<Time<Real>>,
    level: Res<Level>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    let (slopes, colors) = Land::new(seed_of(&time), &level).draw_tile();
    commands.insert_resource(Earth {
        slopes: images.add(slopes),
        colors: images.add(colors),
    });
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Ground {
    #[uniform(0)]
    lights: Lights,
    #[texture(10, sample_type = "float", filterable = false)]
    reaches: Handle<Image>,
    #[texture(1)]
    #[sampler(2)]
    slopes: Handle<Image>,
    #[texture(3)]
    #[sampler(4)]
    colors: Handle<Image>,
    #[texture(5)]
    #[sampler(6)]
    rim_slopes: Handle<Image>,
    #[texture(7)]
    #[sampler(8)]
    rim_colors: Handle<Image>,
    #[uniform(9)]
    patches_from: Vec4,
}

impl LitMaterial for Ground {
    fn lights(&mut self) -> &mut Lights {
        &mut self.lights
    }
}

impl Material2d for Ground {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("ground.wesl")).with_source("embedded"),
        )
    }
}

fn seed_of(time: &Time<Real>) -> u32 {
    time.elapsed().as_nanos() as u32
}

fn lay_level(
    time: Res<Time<Real>>,
    earth: Res<Earth>,
    laid: Query<Entity, With<Laid>>,
    level: Res<Level>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Ground>>,
    mut commands: Commands,
) {
    for before in &laid {
        commands.entity(before).despawn();
    }
    let land = Land::new(seed_of(&time), &level);
    let (rim_slopes, rim_colors) = land.draw_rim();
    commands.spawn((
        DespawnOnExit(Screen::Gameplay),
        Laid,
        Mesh2d(meshes.add(Rectangle::from_size(ARENA_SIZE + 2.0 * ABYSS))),
        MeshMaterial2d(materials.add(Ground {
            lights: Lights::default(),
            reaches: REACHES,
            slopes: earth.slopes.clone(),
            colors: earth.colors.clone(),
            rim_slopes: images.add(rim_slopes),
            rim_colors: images.add(rim_colors),
            patches_from: land.patches_from().extend(0.0).extend(0.0),
        })),
        Transform::from_xyz(0.0, 0.0, GROUND_Z),
    ));
}

struct Canvas {
    size: Vec2,
    corner: Vec2,
    texel: f32,
}

impl Canvas {
    fn draw(&self, height: impl Fn(Vec2) -> f32, color: impl Fn(Vec2) -> Srgba) -> (Image, Image) {
        let size = (self.size / self.texel).as_uvec2();
        let at = |x: u32, y: u32| {
            self.corner + Vec2::new(x as f32 + 0.5, -(y as f32 + 0.5)) * self.texel
        };
        let stride = size.x as usize + 1;
        let heights: Vec<f32> = (0..=size.y)
            .flat_map(|y| (0..=size.x).map(move |x| (x, y)))
            .map(|(x, y)| height(at(x, y)))
            .collect();

        let mut slopes = Vec::new();
        let mut colors = Vec::new();
        for y in 0..size.y {
            for x in 0..size.x {
                let here = y as usize * stride + x as usize;
                let east = (heights[here + 1] - heights[here]) / self.texel;
                let north = (heights[here] - heights[here + stride]) / self.texel;
                slopes.extend([slope_to_byte(east), slope_to_byte(north), 0, u8::MAX]);
                colors.extend(color(at(x, y)).to_u8_array());
            }
        }
        (
            picture(size, slopes, TextureFormat::Rgba8Unorm),
            picture(size, colors, TextureFormat::Rgba8UnormSrgb),
        )
    }
}

struct Land<'a> {
    seed: u32,
    level: &'a Level,
}

impl<'a> Land<'a> {
    fn new(seed: u32, level: &'a Level) -> Self {
        Self { seed, level }
    }

    fn draw_tile(&self) -> (Image, Image) {
        let canvas = Canvas {
            size: Vec2::splat(TILE),
            corner: Vec2::ZERO,
            texel: TILE_TEXEL,
        };
        let (mut slopes, mut colors) = canvas.draw(|at| self.height(at), |at| self.color(at));
        for image in [&mut slopes, &mut colors] {
            image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                ..ImageSamplerDescriptor::linear()
            });
        }
        (slopes, colors)
    }

    fn patches_from(&self) -> Vec2 {
        let bits = self.hash(21, IVec2::ZERO);
        Vec2::new((bits & 0xff) as f32, (bits >> 8 & 0xff) as f32) + 0.5
    }

    fn draw_rim(&self) -> (Image, Image) {
        let size = ARENA_SIZE + 2.0 * ABYSS;
        let canvas = Canvas {
            size,
            corner: Vec2::new(-1.0, 1.0) * size / 2.0,
            texel: RIM_TEXEL,
        };
        canvas.draw(|at| self.bank(at), |at| self.rim_color(at))
    }

    fn height(&self, at: Vec2) -> f32 {
        let swells = 15.0 * self.noise(0, at, 4.0) + 15.0 * self.noise(1, at, 10.0);
        let bumps = 5.5 * self.noise(2, at, 24.0) + 1.3 * self.noise(3, at, 64.0);
        let stone = self.stone(at);
        let slabs = if stone > 0.0 {
            3.5 * smoothstep(0.0, 0.16, self.cracks(at)) + 1.5
        } else {
            0.0
        };
        swells + bumps * (1.0 - 0.6 * stone) + stone * slabs
    }

    fn color(&self, at: Vec2) -> Srgba {
        let patches = self.noise(10, at, 7.0) + 0.5 * self.noise(11, at, 26.0);
        let mut color = EARTH.mix(&LOAM, smoothstep(-0.5, 0.5, patches));

        let stone = self.stone(at);
        if stone > 0.0 {
            let crack = smoothstep(0.0, 0.12, self.cracks(at));
            color = color.mix(&(STONE * (0.45 + 0.55 * crack)), stone);
        }
        (color * self.speckle(at)).with_alpha(1.0)
    }

    fn rim_color(&self, at: Vec2) -> Srgba {
        let outside = -self.level.wall_clearance(at);
        if outside <= -FOOT {
            return Srgba::NONE;
        }
        let bank = smoothstep(0.0, 8.0, outside);
        let foot = 1.0 - 0.6 * smoothstep(FOOT, 0.0, outside.abs());
        let ragged = 9.0 * self.noise(15, at, 41.0);
        let inwards = smoothstep(CREST - 12.0, ABYSS, outside + ragged);
        let fall = smoothstep(ABYSS - 4.0, CREST, beyond_edge(at) + ragged)
            * (1.0 - DARKER_INSIDE_ROCK * inwards);
        let color = LinearRgba::from(BANK * (foot * fall * self.speckle(at))) * bank;
        let ground_left = (1.0 - bank) * foot.powf(2.2);
        color.with_alpha(1.0 - ground_left).into()
    }

    fn speckle(&self, at: Vec2) -> f32 {
        1.0 + 0.12 * self.noise(16, at, 179.0)
    }

    fn stone(&self, at: Vec2) -> f32 {
        let outcrop = self.noise(4, at, 5.0) + 0.35 * self.noise(5, at, 20.0);
        smoothstep(0.3, 0.42, outcrop)
    }

    fn bank(&self, at: Vec2) -> f32 {
        let outside = -self.level.wall_clearance(at);
        if outside <= 0.0 {
            return 0.0;
        }
        let ragged = 1.0 + 0.5 * self.noise(6, at, 20.0) + 0.2 * self.noise(7, at, 53.0);
        BANK_HEIGHT * ragged * smoothstep(0.0, BANK_WIDTH, outside)
            - 60.0 * smoothstep(CREST, ABYSS, beyond_edge(at))
    }

    fn cracks(&self, at: Vec2) -> f32 {
        let healed = 0.7 * self.noise(17, at, 15.0).max(0.0);
        let bend = Vec2::new(self.noise(8, at, 18.0), self.noise(9, at, 18.0));
        let at = at / TILE * SLABS + 0.7 * bend;
        let cell = at.floor();
        let (mut nearest, mut second) = (f32::MAX, f32::MAX);
        for y in -1..=1 {
            for x in -1..=1 {
                let neighbour = cell + Vec2::new(x as f32, y as f32);
                let bits = self.hash(20, wrapped(neighbour, Vec2::splat(SLABS)));
                let jitter =
                    Vec2::new((bits & 0xffff) as f32, (bits >> 16) as f32) / u16::MAX as f32;
                let distance = at.distance(neighbour + jitter);
                second = second.min(distance.max(nearest));
                nearest = nearest.min(distance);
            }
        }
        second - nearest + healed
    }

    fn noise(&self, layer: u32, at: Vec2, cells: f32) -> f32 {
        self.stretched_noise(layer, at, Vec2::splat(cells))
    }

    fn stretched_noise(&self, layer: u32, at: Vec2, cells: Vec2) -> f32 {
        let at = at / TILE * cells;
        let cell = at.floor();
        let inside = at - cell;
        let near = wrapped(cell, cells);
        let far = wrapped(cell + 1.0, cells);
        let pull = |x, y, corner| {
            let bits = self.hash(layer, IVec2::new(x, y));
            Vec2::from_angle(bits as f32 / u32::MAX as f32 * TAU).dot(inside - corner)
        };
        let ease = inside * inside * inside * (inside * (inside * 6.0 - 15.0) + 10.0);
        let low = pull(near.x, near.y, Vec2::ZERO).lerp(pull(far.x, near.y, Vec2::X), ease.x);
        let high = pull(near.x, far.y, Vec2::Y).lerp(pull(far.x, far.y, Vec2::ONE), ease.x);
        low.lerp(high, ease.y) * SQRT_2
    }

    fn hash(&self, layer: u32, cell: IVec2) -> u32 {
        [layer, cell.x as u32, cell.y as u32]
            .into_iter()
            .fold(scramble(self.seed), |bits, next| {
                scramble(bits ^ next.wrapping_mul(0x9e37_79b9))
            })
    }
}

fn beyond_edge(at: Vec2) -> f32 {
    let beyond = at.abs() - ARENA_SIZE / 2.0;
    beyond.max(Vec2::ZERO).length() + beyond.max_element().min(0.0)
}

fn wrapped(cell: Vec2, cells: Vec2) -> IVec2 {
    cell.as_ivec2().rem_euclid(cells.as_ivec2())
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn scramble(bits: u32) -> u32 {
    let bits = (bits ^ (bits >> 16)).wrapping_mul(0x7feb_352d);
    let bits = (bits ^ (bits >> 15)).wrapping_mul(0x846c_a68b);
    bits ^ (bits >> 16)
}

fn slope_to_byte(slope: f32) -> u8 {
    ((slope / STEEPEST * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8
}

fn picture(size: UVec2, bytes: Vec<u8>, format: TextureFormat) -> Image {
    let extent = Extent3d {
        width: size.x,
        height: size.y,
        depth_or_array_layers: 1,
    };
    let mut image = Image::new(
        extent,
        TextureDimension::D2,
        bytes,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

#[cfg(test)]
mod tests {
    use bevy::asset::AssetPlugin;

    use super::*;
    use crate::gameplay::testing::{playing, run_frames};

    fn bytes_of<const N: usize>(
        app: &mut App,
        images: impl Fn(&Ground) -> [&Handle<Image>; N],
    ) -> [Vec<u8>; N] {
        let ground = app
            .world_mut()
            .query::<&MeshMaterial2d<Ground>>()
            .single(app.world())
            .unwrap()
            .0
            .clone();
        let grounds = app.world().resource::<Assets<Ground>>();
        let held = app.world().resource::<Assets<Image>>();
        images(grounds.get(&ground).unwrap())
            .map(|image| held.get(image).unwrap().data.clone().unwrap())
    }

    fn laid(app: &mut App) -> (Vec<u8>, Vec<u8>) {
        let [slopes, colors] = bytes_of(app, |ground| [&ground.slopes, &ground.colors]);
        (slopes, colors)
    }

    fn rock(app: &mut App) -> [Vec<u8>; 2] {
        bytes_of(app, |ground| [&ground.rim_slopes, &ground.rim_colors])
    }

    fn go_to(app: &mut App, phase: Phase) {
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(phase);
        run_frames(app, 1);
    }

    fn with_ground() -> App {
        playing((
            AssetPlugin::default(),
            |app: &mut App| {
                app.init_asset::<Image>()
                    .init_asset::<Mesh>()
                    .init_asset::<Ground>();
            },
            lay_ground,
        ))
    }

    fn all_over_a_tile() -> impl Iterator<Item = Vec2> {
        let steps = (TILE / 10.0) as i32;
        (0..=steps)
            .flat_map(move |y| (0..=steps).map(move |x| Vec2::new(x as f32, y as f32) * 10.0))
    }

    #[test]
    fn a_body_stops_with_its_edge_on_the_wall() {
        assert_eq!(
            Level::default().clamp(Vec2::new(10_000.0, -10_000.0), 10.0),
            Vec2::new(1790.0, -950.0)
        );
    }

    #[test]
    fn a_position_inside_is_unchanged() {
        let inside = Vec2::new(12.0, -34.0);
        assert_eq!(Level::default().clamp(inside, 10.0), inside);
    }

    #[test]
    fn a_body_that_touches_the_wall_is_inside_and_one_that_reaches_into_it_is_not() {
        let wall = ARENA_SIZE.x / 2.0;
        for side in [-1.0, 1.0] {
            assert!(Level::default().has_room(Vec2::new(side * (wall - 10.0), 0.0), 10.0));
            assert!(!Level::default().has_room(Vec2::new(side * (wall - 9.0), 0.0), 10.0));
        }
    }

    #[test]
    fn a_picture_never_shows_what_lies_beyond_the_bank() {
        let size = Vec2::new(1280.0, 720.0);
        let shown = Rect::from_center_size(Vec2::ZERO, ARENA_SIZE).inflate(ABYSS);
        for around in [Vec2::ZERO, ARENA_SIZE, -ARENA_SIZE, Vec2::new(900.0, 1e6)] {
            let frame = frame(around, size);
            assert!(frame.size().abs_diff_eq(size, 0.01));
            assert_eq!(frame.union(shown), shown, "around {around}");
        }
    }

    #[test]
    fn a_picture_is_centred_on_its_subject_away_from_the_bank() {
        let around = Vec2::new(300.0, -200.0);
        assert_eq!(frame(around, Vec2::new(1280.0, 720.0)).center(), around);
    }

    #[test]
    fn a_picture_larger_than_the_level_is_centred_on_it() {
        let frame = frame(ARENA_SIZE, 2.0 * ARENA_SIZE);
        assert_eq!(frame.center(), Vec2::ZERO);
    }

    #[test]
    fn the_land_goes_on_without_a_seam_where_its_tile_repeats() {
        let level = Level::default();
        let land = Land::new(3, &level);
        for along in 0..200 {
            let along = along as f32 * TILE / 200.0;
            for (edge, step) in [
                (Vec2::new(0.0, along), Vec2::X),
                (Vec2::new(along, 0.0), Vec2::Y),
            ] {
                let (here, there) = (edge + 0.5 * step, edge + (TILE + 0.5) * step);
                assert!((land.height(here) - land.height(there)).abs() < 0.05);
                let (here, there) = (land.color(here), land.color(there));
                assert!((here.luminance() - there.luminance()).abs() < 0.02);
            }
        }
    }

    #[test]
    fn another_try_brings_a_different_ground() {
        let mut app = with_ground();
        let first = laid(&mut app);
        run_frames(&mut app, 2);
        assert!(laid(&mut app) == first);

        go_to(&mut app, Phase::Lost);
        app.world_mut()
            .resource_mut::<NextState<Screen>>()
            .set(Screen::Gameplay);
        go_to(&mut app, Phase::Fighting);
        let second = laid(&mut app);
        assert!(second.0 != first.0);
        assert!(second.1 != first.1);
    }

    #[test]
    fn the_next_wave_shows_the_rock_of_its_own_level_on_the_same_earth() {
        let mut app = with_ground();
        let (earth, rock) = (laid(&mut app), rock(&mut app));
        go_to(&mut app, Phase::Break);
        app.insert_resource(Level::with_maze(1));
        go_to(&mut app, Phase::Fighting);
        assert!(laid(&mut app) == earth);
        assert!(self::rock(&mut app) != rock);
    }

    #[test]
    fn every_run_lays_the_patches_of_its_ground_elsewhere_and_centres_none_on_the_start() {
        let layouts: Vec<Vec2> = (0..20)
            .map(|seed| Land::new(seed, &Level::default()).patches_from())
            .collect();
        for (index, layout) in layouts.iter().enumerate() {
            assert_eq!(layout.fract(), Vec2::splat(0.5));
            assert!(!layouts[..index].contains(layout));
        }
    }

    #[test]
    fn the_land_rises_right_behind_the_line_that_stops_a_body() {
        let edge = ARENA_SIZE / 2.0;
        for seed in 0..20 {
            let level = Level::default();
            let land = Land::new(seed, &level);
            for along in -9..=9 {
                let along = along as f32 / 10.0;
                for (foot, out) in [
                    (Vec2::new(edge.x, along * edge.y), Vec2::X),
                    (Vec2::new(along * edge.x, edge.y), Vec2::Y),
                ] {
                    for side in [-1.0, 1.0] {
                        let (foot, out) = (side * foot, side * out);
                        assert_eq!(land.bank(foot), 0.0);
                        let crest = land.bank(foot + out * BANK_WIDTH);
                        assert!(crest > BANK_HEIGHT / 4.0, "{crest} at {foot}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_ground_is_uneven_but_flat_enough_to_draw_its_slopes() {
        for seed in 0..5 {
            let level = Level::default();
            let land = Land::new(seed, &level);
            let slopes: Vec<f32> = all_over_a_tile()
                .map(|at| (land.height(at + Vec2::X * TILE_TEXEL) - land.height(at)) / TILE_TEXEL)
                .collect();
            let steep = |least: f32| {
                let steep = slopes.iter().filter(|slope| slope.abs() > least);
                steep.count() as f32 / slopes.len() as f32
            };
            assert!(steep(0.15) > 0.3, "{}", steep(0.15));
            assert!(steep(STEEPEST) < 0.01, "{}", steep(STEEPEST));
        }
    }

    #[test]
    fn the_ground_is_much_darker_than_gold_everywhere() {
        let gold = Color::srgb(0.85, 0.55, 0.1).luminance();
        for seed in 0..5 {
            let level = Level::default();
            let land = Land::new(seed, &level);
            let brightest = all_over_a_tile()
                .map(|at| land.color(at).luminance())
                .fold(0.0, f32::max);
            assert!(brightest < gold / 1.5, "{brightest} against {gold}");
        }
    }

    #[test]
    fn a_body_slides_along_a_wall_and_never_comes_through_it() {
        let level = Level::with_a_wall_from_100_to_160_open_around_y_250();
        let at = level.walk(Vec2::ZERO, Vec2::new(900.0, 60.0), 16.0);
        assert!((at.x - 84.0).abs() < 1.0, "{at}");
        assert!(at.y > 50.0, "{at}");
        let through = level.walk(Vec2::new(0.0, 250.0), Vec2::new(900.0, 250.0), 24.0);
        assert!(through.distance(Vec2::new(900.0, 250.0)) < 1.0, "{through}");
    }

    #[test]
    fn a_line_is_free_through_an_opening_as_wide_as_the_body_and_not_through_a_wall() {
        let level = Level::with_a_wall_from_100_to_160_open_around_y_250();
        let is_free =
            |y: f32, radius| level.has_free_line(Vec2::new(0.0, y), Vec2::new(300.0, y), radius);
        assert!(is_free(250.0, 24.0));
        assert!(is_free(200.0, 0.0));
        assert!(!is_free(200.0, 24.0));
        assert!(!is_free(0.0, 0.0));
        let wall = level
            .wall_between(Vec2::ZERO, Vec2::new(300.0, 0.0))
            .unwrap();
        assert!((100.0..104.0).contains(&wall.x), "{wall}");
    }

    #[test]
    fn the_nearest_target_in_sight_is_picked() {
        let targets = [Vec2::new(9.0, 0.0), Vec2::new(0.0, -3.0), Vec2::splat(5.0)];
        let nearest = |targets: &[Vec2]| {
            Level::default().nearest_in_sight(Vec2::ZERO, targets.iter().copied(), 4.0)
        };
        assert_eq!(nearest(&targets), Some(targets[1]));
        assert_eq!(nearest(&[]), None);
    }

    #[test]
    fn a_target_behind_a_wall_is_left_for_one_that_can_be_hit() {
        let level = Level::with_a_wall_from_100_to_160_open_around_y_250();
        let behind = Vec2::new(200.0, 0.0);
        let free = Vec2::new(-400.0, 0.0);
        let nearest =
            |targets: &[Vec2]| level.nearest_in_sight(Vec2::ZERO, targets.iter().copied(), 4.0);
        assert_eq!(nearest(&[behind, free]), Some(free));
        assert_eq!(nearest(&[behind]), None);
    }
}
