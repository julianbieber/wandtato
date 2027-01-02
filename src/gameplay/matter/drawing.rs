//! Shows loose matter: what lies near the camera as part of the ground, what flies and steams
//! below the bodies, and what glows above the darkness.

use std::f32::consts::TAU;

use bevy::{
    asset::{AssetEventSystems, AssetPath, RenderAssetUsages, embedded_asset, embedded_path},
    camera::visibility::NoFrustumCulling,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{
        AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat, TextureUsages,
    },
    shader::ShaderRef,
    sprite_render::{AlphaMode2d, Material2d},
};

use super::{
    Flying, Grains, Matter,
    arcs::Arcs,
    lying::{CELL, CHUNK, Changes, Column, HIGHEST, Lying, cell_at, centre_of},
    steam::Puff,
};
use crate::{
    gameplay::{
        combat::Radius,
        enemy::Enemy,
        light::{GlowTime, Lights, LitMaterial, REACHES, lit_material},
        player::Player,
    },
    screens::Screen,
};

const LYING_Z: f32 = -8.0;
const FLYING_Z: f32 = -2.0;
const GLOWING_Z: f32 = 1.95;

const CHUNK_SIZE: f32 = CHUNK as f32 * CELL;
const BYTES: usize = 2;
const HEIGHTS: u8 = 8;
const SHADES: u8 = 32;
const MOST_KINDS: usize = 16;
const _: () = assert!(HIGHEST < HEIGHTS as usize && Matter::ALL.len() <= MOST_KINDS);

const DULLED_AT_REST: f32 = 0.5;
const ICE_IN_ANY_LIGHT: f32 = 0.85;
const BLUE_IN_ANY_LIGHT: f32 = 0.8;

const STREAK_TIME: f32 = 0.022;
const LONGEST_STREAK: f32 = 9.0;
const NEARER_PER_HEIGHT: f32 = 0.02;
const NEAREST: f32 = 1.9;

const FLAME_HEIGHT: f32 = 13.0;
const FLAME_WIDTH: f32 = 3.4;
const FLAME_TIP: f32 = 0.25;
const FLAME_SWAY: f32 = 2.5;
const FLAME_HEART: f32 = 0.5;
const ONE_FLAME_OVER_BODIES_IN: i32 = 5;

const FLAME: Vec3 = Vec3::new(1.0, 0.24, 0.02);
const FLAME_CORE: Vec3 = Vec3::new(1.0, 0.72, 0.2);
const WHITE_HOT: Vec3 = Vec3::new(1.0, 0.72, 0.28);
const RED_HOT: Vec3 = Vec3::new(1.0, 0.2, 0.02);
const DARK_RED: Vec3 = Vec3::new(0.28, 0.02, 0.0);

const ARC_GLOW: Vec4 = Vec4::new(1.0, 0.85, 0.25, 0.3);
const ARC_CORE: Vec4 = Vec4::new(1.0, 1.0, 0.85, 1.0);
const ARC_GLOW_WIDTH: f32 = 6.0;
const ARC_WIDTH: f32 = 1.8;

const STEAM: Vec3 = Vec3::new(1.35, 1.8, 2.6);
const STEAM_OPACITY: f32 = 0.32;
const STEAM_APPEARS_OVER: f32 = 0.06;
const STEAM_CLEARS_FROM: f32 = 0.65;
const WISPS: usize = 3;
const WISP_REACH: f32 = 0.95;
const WISP_SWAY: f32 = 0.6;
const WISP_CORNERS: usize = 12;

pub fn draw(app: &mut App) {
    embedded_asset!(app, "matter.wesl");
    app.add_plugins((lit_material::<Ground>, lit_material::<Air>))
        .init_resource::<Window>()
        .add_systems(OnEnter(Screen::Gameplay), spawn_pictures)
        .add_systems(
            PostUpdate,
            (draw_lying, draw_flying)
                .chain()
                .after(TransformSystems::Propagate)
                .before(AssetEventSystems)
                .run_if(in_state(Screen::Gameplay)),
        );
}

fn shader() -> ShaderRef {
    ShaderRef::Path(AssetPath::from_path_buf(embedded_path!("matter.wesl")).with_source("embedded"))
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Ground {
    #[uniform(0)]
    lights: Lights,
    #[texture(10, sample_type = "float", filterable = false)]
    reaches: Handle<Image>,
    #[texture(1, sample_type = "u_int")]
    grains: Handle<Image>,
    #[uniform(2)]
    look: Look,
}

#[derive(ShaderType, Clone)]
struct Look {
    corner: Vec4,
    colors: [Vec4; MOST_KINDS],
}

impl LitMaterial for Ground {
    fn lights(&mut self) -> &mut Lights {
        &mut self.lights
    }
}

impl Material2d for Ground {
    fn fragment_shader() -> ShaderRef {
        shader()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Air {
    #[uniform(0)]
    lights: Lights,
    #[texture(10, sample_type = "float", filterable = false)]
    reaches: Handle<Image>,
}

impl LitMaterial for Air {
    fn lights(&mut self) -> &mut Lights {
        &mut self.lights
    }
}

impl Material2d for Air {
    fn fragment_shader() -> ShaderRef {
        shader()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

#[derive(Component)]
struct FlyingPicture;

#[derive(Component)]
struct GlowingPicture;

#[derive(Resource, Default)]
struct Window {
    first: IVec2,
    chunks: IVec2,
    bytes: Vec<u8>,
}

impl Window {
    fn around(view: Rect) -> (IVec2, IVec2) {
        let first = (view.min / CHUNK_SIZE).floor().as_ivec2();
        let chunks = (view.size() / CHUNK_SIZE).ceil().as_ivec2() + 1;
        (first, chunks)
    }

    fn move_to(&mut self, (first, chunks): (IVec2, IVec2)) -> bool {
        if (first, chunks) == (self.first, self.chunks) {
            return false;
        }
        let cells = (chunks * CHUNK).as_uvec2();
        self.first = first;
        self.chunks = chunks;
        self.bytes = vec![0; cells.element_product() as usize * BYTES];
        true
    }

    fn redraw(&mut self, lying: &Lying) {
        let side = CHUNK as usize;
        let stride = self.chunks.x as usize * side * BYTES;
        self.bytes.fill(0);
        for y in 0..self.chunks.y {
            for x in 0..self.chunks.x {
                let Some(columns) = lying.chunk(self.first + IVec2::new(x, y)) else {
                    continue;
                };
                let corner = y as usize * side * stride + x as usize * side * BYTES;
                for (row, columns) in columns.chunks_exact(side).enumerate() {
                    let start = corner + row * stride;
                    let texels = self.bytes[start..start + side * BYTES].chunks_exact_mut(BYTES);
                    for (texel, column) in texels.zip(columns) {
                        texel.copy_from_slice(&texel_of(column));
                    }
                }
            }
        }
    }

    fn retouch(&mut self, cell: IVec2, column: &Column) -> bool {
        let at = cell - self.first * CHUNK;
        let cells = self.chunks * CHUNK;
        if at.cmplt(IVec2::ZERO).any() || at.cmpge(cells).any() {
            return false;
        }
        let start = (at.y * cells.x + at.x) as usize * BYTES;
        self.bytes[start..start + BYTES].copy_from_slice(&texel_of(column));
        true
    }

    fn picture(&self) -> Image {
        let cells = (self.chunks * CHUNK).as_uvec2();
        let mut image = Image::new(
            Extent3d {
                width: cells.x,
                height: cells.y,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            self.bytes.clone(),
            TextureFormat::Rg8Uint,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
        image
    }

    fn area(&self) -> Rect {
        let corner = self.first.as_vec2() * CHUNK_SIZE;
        Rect::from_corners(corner, corner + self.chunks.as_vec2() * CHUNK_SIZE)
    }
}

fn texel_of(column: &Column) -> [u8; BYTES] {
    column.top().map_or([0; BYTES], |grain| {
        let height = column.height() as u8;
        [grain.matter as u8, grain.shade % SHADES * HEIGHTS + height]
    })
}

fn spawn_pictures(
    mut window: ResMut<Window>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut grounds: ResMut<Assets<Ground>>,
    mut airs: ResMut<Assets<Air>>,
    mut colors: ResMut<Assets<ColorMaterial>>,
    mut commands: Commands,
) {
    *window = Window::default();
    let mut colors_at_rest = [Vec4::ZERO; MOST_KINDS];
    for matter in Matter::ALL {
        let color = LinearRgba::from(matter.traits().color) * DULLED_AT_REST;
        let keeps_color = match matter {
            Matter::Water => BLUE_IN_ANY_LIGHT,
            Matter::Ice => ICE_IN_ANY_LIGHT,
            _ => 0.0,
        };
        colors_at_rest[matter as usize] = color.to_vec3().extend(keeps_color);
    }
    commands.spawn((
        DespawnOnExit(Screen::Gameplay),
        NoFrustumCulling,
        Mesh2d(meshes.add(Rectangle::from_length(1.0))),
        MeshMaterial2d(grounds.add(Ground {
            lights: Lights::default(),
            reaches: REACHES,
            grains: images.add(Image::new_fill(
                Extent3d::default(),
                TextureDimension::D2,
                &[0; BYTES],
                TextureFormat::Rg8Uint,
                RenderAssetUsages::RENDER_WORLD,
            )),
            look: Look {
                corner: Vec4::ZERO,
                colors: colors_at_rest,
            },
        })),
        Transform::from_xyz(0.0, 0.0, LYING_Z),
    ));
    commands.spawn((
        DespawnOnExit(Screen::Gameplay),
        FlyingPicture,
        NoFrustumCulling,
        Mesh2d(meshes.add(Quads::default().mesh())),
        MeshMaterial2d(airs.add(Air {
            lights: Lights::default(),
            reaches: REACHES,
        })),
        Transform::from_xyz(0.0, 0.0, FLYING_Z),
    ));
    commands.spawn((
        DespawnOnExit(Screen::Gameplay),
        GlowingPicture,
        NoFrustumCulling,
        Mesh2d(meshes.add(Quads::default().mesh())),
        MeshMaterial2d(colors.add(ColorMaterial::default())),
        Transform::from_xyz(0.0, 0.0, GLOWING_Z),
    ));
}

type Eye<'w, 's> = Single<'w, 's, (&'static GlobalTransform, &'static Projection), With<Camera2d>>;

fn view_of(eye: &Eye) -> Option<Rect> {
    let (at, projection) = **eye;
    let Projection::Orthographic(projection) = projection else {
        return None;
    };
    let at = at.translation().truncate();
    Some(Rect::from_corners(
        projection.area.min + at,
        projection.area.max + at,
    ))
}

fn draw_lying(
    eye: Eye,
    mut grains: ResMut<Grains>,
    mut window: ResMut<Window>,
    ground: Single<(&MeshMaterial2d<Ground>, &mut Transform)>,
    mut grounds: ResMut<Assets<Ground>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(view) = view_of(&eye) else {
        return;
    };
    let changes = grains.bypass_change_detection().lying.take_changes();
    let lying = &grains.lying;
    let has_moved = window.move_to(Window::around(view));
    let is_stale = match changes {
        Changes::In(cells) if !has_moved => {
            cells
                .into_iter()
                .filter(|cell| window.retouch(*cell, &lying.column(*cell)))
                .count()
                > 0
        }
        _ => {
            window.redraw(lying);
            true
        }
    };
    if !is_stale {
        return;
    }
    let (material, mut transform) = ground.into_inner();
    let Some(mut material) = grounds.get_mut(&material.0) else {
        return;
    };
    let area = window.area();
    material.look.corner = (window.first * CHUNK).as_vec2().extend(CELL).extend(0.0);
    transform.translation = area.center().extend(LYING_Z);
    transform.scale = area.size().extend(1.0);
    if let Err(error) = images.insert(&material.grains, window.picture()) {
        warn!("what lies on the ground cannot be drawn: {error}");
    }
}

fn draw_flying(
    eye: Eye,
    grains: Res<Grains>,
    arcs: Query<&Arcs>,
    time: Res<GlowTime>,
    bodies: Query<(&Transform, &Radius), Or<(With<Player>, With<Enemy>)>>,
    flying_picture: Single<&Mesh2d, With<FlyingPicture>>,
    glowing_picture: Single<&Mesh2d, (With<GlowingPicture>, Without<FlyingPicture>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut was_empty: Local<[bool; 2]>,
) {
    let Some(view) = view_of(&eye) else {
        return;
    };
    let view = view.inflate(LONGEST_STREAK);
    let mut dull = Quads::default();
    let mut bright = Quads::default();
    for puff in grains.steam.thick() {
        if view.inflate(2.0 * puff.reach()).contains(puff.at) {
            dull.add_puff(puff, time.seconds);
        }
    }
    let is_covered = |at: Vec2| {
        bodies.iter().any(|(body, radius)| {
            body.translation.truncate().distance_squared(at) < radius.0 * radius.0
        })
    };
    for flying in grains.flying.iter().filter(|it| view.contains(it.at)) {
        let color = LinearRgba::from(flying.grain.matter.traits().color);
        let quad = Quad::flying(flying);
        let color = color * shade_of(flying.grain.shade);
        dull.add(&quad, color.to_vec3().extend(1.0));
        if flying.grain.matter.glows_for().is_some() && !is_covered(flying.at) {
            bright.add(&quad, glow(flying.heat));
        }
    }
    for ember in grains
        .glowing
        .iter()
        .filter(|it| it.matter == Matter::Ember)
    {
        let at = centre_of(ember.cell);
        let is_on_top = || {
            let top = grains.lying.column(ember.cell).top();
            top.is_some_and(|grain| grain.matter == Matter::Ember)
        };
        if view.contains(at) && is_on_top() && !is_covered(at) {
            bright.add(&Quad::lying(at), glow(ember.heat));
        }
    }
    let mut flames: Vec<(Vec2, f32)> = grains
        .burning()
        .filter(|(at, _)| view.contains(*at))
        .filter(|(at, _)| {
            let hides_a_body = is_covered(*at) || is_covered(*at + Vec2::Y * FLAME_HEIGHT / 2.0);
            !hides_a_body || is_drawn_over_bodies(*at)
        })
        .collect();
    flames.sort_by(|(a, _), (b, _)| b.y.total_cmp(&a.y));
    for (at, heat) in flames {
        bright.add_flame(at, heat, time.seconds);
    }
    for (width, color) in [(ARC_GLOW_WIDTH, ARC_GLOW), (ARC_WIDTH, ARC_CORE)] {
        for arcs in &arcs {
            let color = color * Vec4::ONE.with_w(arcs.strength());
            for (from, to) in arcs.pieces() {
                bright.add(&Quad::between(from, to, width), color);
            }
        }
    }
    let pictures = [(&flying_picture.0, dull), (&glowing_picture.0, bright)];
    for ((picture, quads), was_empty) in pictures.into_iter().zip(&mut *was_empty) {
        let is_empty = quads.corners.is_empty();
        if is_empty && *was_empty {
            continue;
        }
        *was_empty = is_empty;
        if let Err(error) = meshes.insert(picture, quads.mesh()) {
            warn!("what flies about cannot be drawn: {error}");
        }
    }
}

fn is_drawn_over_bodies(flame: Vec2) -> bool {
    let cell = cell_at(flame);
    (cell.x + 2 * cell.y).rem_euclid(ONE_FLAME_OVER_BODIES_IN) == 0
}

fn shade_of(shade: u8) -> f32 {
    0.65 + 0.7 * (shade % SHADES) as f32 / SHADES as f32
}

fn glow(heat: f32) -> Vec4 {
    let heat = heat.clamp(0.0, 1.0);
    let color = if heat > 0.5 {
        RED_HOT.lerp(WHITE_HOT, heat * 2.0 - 1.0)
    } else {
        DARK_RED.lerp(RED_HOT, heat * 2.0)
    };
    color.extend((heat * 5.0).min(1.0))
}

struct Quad {
    at: Vec2,
    along: Vec2,
    across: Vec2,
}

impl Quad {
    fn lying(at: Vec2) -> Self {
        Self {
            at,
            along: Vec2::X * CELL / 2.0,
            across: Vec2::Y * CELL / 2.0,
        }
    }

    fn between(from: Vec2, to: Vec2, width: f32) -> Self {
        let along = (to - from) / 2.0;
        Self {
            at: from + along,
            along,
            across: along.normalize_or_zero().perp() * width / 2.0,
        }
    }

    fn flying(flying: &Flying) -> Self {
        let size = CELL * (1.0 + flying.height * NEARER_PER_HEIGHT).min(NEAREST);
        let speed = flying.velocity.length();
        let length = (speed * STREAK_TIME).min(LONGEST_STREAK);
        if length <= size {
            let half = size / 2.0;
            return Self {
                at: flying.at,
                along: Vec2::X * half,
                across: Vec2::Y * half,
            };
        }
        let along = flying.velocity / speed;
        Self {
            at: flying.at,
            along: along * length / 2.0,
            across: along.perp() * size / 2.0,
        }
    }
}

#[derive(Default)]
struct Quads {
    corners: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
}

impl Quads {
    fn add(&mut self, quad: &Quad, color: Vec4) {
        let Quad { at, along, across } = *quad;
        for corner in [
            at - along - across,
            at + along - across,
            at + along + across,
            at - along + across,
        ] {
            self.corners.push(corner.extend(0.0).to_array());
            self.colors.push(color.to_array());
        }
    }

    fn add_flame(&mut self, at: Vec2, heat: f32, seconds: f32) {
        let phase = (at.dot(Vec2::new(12.9898, 78.233)).sin() * 43758.547).fract() * TAU;
        let beat = 0.5 + 0.5 * (seconds * 13.0 + phase).sin();
        let size = heat.clamp(0.0, 1.0).sqrt();
        let height = FLAME_HEIGHT * size * (0.45 + 0.55 * beat);
        let sway = Vec2::X * FLAME_SWAY * (seconds * 7.0 + 2.0 * phase).sin();
        for (share, color, opacity) in [(1.0, FLAME, 0.75), (FLAME_HEART, FLAME_CORE, 0.9)] {
            let foot = Vec2::X * FLAME_WIDTH / 2.0 * (0.5 + 0.5 * share);
            let tip = at + (Vec2::Y * height + sway) * share;
            for corner in [
                at - foot,
                at + foot,
                tip + foot * FLAME_TIP,
                tip - foot * FLAME_TIP,
            ] {
                self.corners.push(corner.extend(0.0).to_array());
                self.colors.push(color.extend(opacity).to_array());
            }
        }
    }

    fn add_puff(&mut self, puff: &Puff, seconds: f32) {
        let phase = (puff.at.dot(Vec2::new(12.9898, 78.233)).sin() * 43758.547).fract() * TAU;
        let faded = puff.faded();
        let appeared = (faded / STEAM_APPEARS_OVER).min(1.0);
        let left = ((1.0 - faded) / (1.0 - STEAM_CLEARS_FROM)).clamp(0.0, 1.0);
        let strength = STEAM_OPACITY * appeared * left;
        for wisp in 0..WISPS {
            let turn = phase + wisp as f32 * TAU / WISPS as f32;
            let sway = turn + seconds * (0.5 + 0.13 * wisp as f32);
            let at = puff.at + Vec2::from_angle(sway) * puff.reach() * WISP_SWAY;
            let swell = 0.5 + 0.5 * (seconds * 1.7 + 5.0 * turn).sin();
            let reach = puff.reach() * WISP_REACH * (0.6 + 0.4 * swell) * (0.5 + 0.5 * appeared);
            let thickness = (1.0 - swell).powi(2).max(0.15);
            self.add_soft_disc(at, reach, STEAM.extend(strength * thickness));
        }
    }

    fn add_soft_disc(&mut self, at: Vec2, reach: f32, color: Vec4) {
        let rim = |corner: usize| {
            at + Vec2::from_angle(corner as f32 * TAU / WISP_CORNERS as f32) * reach
        };
        let clear = color.with_w(0.0);
        for first in (0..WISP_CORNERS).step_by(2) {
            self.corners.push(at.extend(0.0).to_array());
            self.colors.push(color.to_array());
            for corner in first..=first + 2 {
                self.corners.push(rim(corner).extend(0.0).to_array());
                self.colors.push(clear.to_array());
            }
        }
    }

    fn mesh(mut self) -> Mesh {
        if self.corners.is_empty() {
            self.corners = vec![[0.0; 3]; 4];
            self.colors = vec![[0.0; 4]; 4];
        }
        let quads = self.corners.len() as u32 / 4;
        let indices = (0..quads)
            .flat_map(|quad| [0, 1, 2, 0, 2, 3].map(|corner| 4 * quad + corner))
            .collect();
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.corners)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(indices))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::arena::Level;
    use crate::gameplay::matter::Grain;

    fn seen_from(eye: Vec2, lying: &Lying) -> Window {
        let mut window = Window::default();
        window.move_to(Window::around(Rect::from_center_size(
            eye,
            Vec2::new(1280.0, 720.0),
        )));
        window.redraw(lying);
        window
    }

    fn texel(window: &Window, at: Vec2) -> &[u8] {
        let cell = cell_at(at) - window.first * CHUNK;
        let start = (cell.y * window.chunks.x * CHUNK + cell.x) as usize * BYTES;
        &window.bytes[start..start + BYTES]
    }

    #[test]
    fn the_picture_covers_all_that_the_camera_sees() {
        for eye in [Vec2::ZERO, Vec2::new(-731.0, 1999.5), Vec2::splat(127.9)] {
            let view = Rect::from_center_size(eye, Vec2::new(1280.0, 720.0));
            let area = seen_from(eye, &Lying::default()).area();
            assert_eq!(area.union(view), area);
        }
    }

    #[test]
    fn a_grain_is_drawn_where_it_lies_wherever_the_camera_is() {
        let at = Vec2::new(-77.0, 131.0);
        let grain = Grain {
            matter: Matter::Chip,
            shade: 3,
        };
        let mut lying = Lying::default();
        lying.rest(grain, at, Vec2::X, &Level::default());
        for eye in [Vec2::ZERO, Vec2::new(300.0, -150.0)] {
            let window = seen_from(eye, &lying);
            assert_eq!(texel(&window, at), [Matter::Chip as u8, 3 * HEIGHTS + 1]);
            assert_eq!(window.bytes.iter().filter(|byte| **byte > 0).count(), 2);
        }
    }

    #[test]
    fn a_single_grain_is_added_to_the_picture_only_in_sight() {
        let grain = Grain {
            matter: Matter::Earth,
            shade: 0,
        };
        let mut lying = Lying::default();
        let mut window = seen_from(Vec2::ZERO, &lying);
        for (at, is_seen) in [(Vec2::new(5.0, -300.0), true), (Vec2::X * 5000.0, false)] {
            let cell = cell_at(at);
            if is_seen {
                lying.rest(grain, at, Vec2::X, &Level::default());
            }
            assert_eq!(window.retouch(cell, &lying.column(cell)), is_seen);
        }
        assert!(window.bytes == seen_from(Vec2::ZERO, &lying).bytes);
        assert!(window.bytes.iter().any(|byte| *byte > 0));
    }
}
