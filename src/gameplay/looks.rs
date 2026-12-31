//! What the player and the enemies look like: their pictures, how they turn and step,
//! and the eyes that show in the dark. Changes nothing about how a fight goes.

use std::f32::consts::FRAC_PI_2;

use bevy::{
    asset::{embedded_asset, load_embedded_asset},
    prelude::*,
};

use super::{Pause, Step, combat::Radius, enemy::Kind, player::Player};

const PIXELS_PER_UNIT: f32 = 2.0;
const STEPS: [f32; 4] = [0.0, 1.0, 0.0, 2.0];
const TURN_SPEED: f32 = 14.0;

const PLAYER_Z: f32 = 0.4;
const ONE_ABOVE_THE_OTHER: f32 = 0.0001;
const SAME_KIND_LAYERS: u32 = 500;

const ABOVE_DARKNESS: f32 = 2.0;
const COVERED_WITHIN: f32 = 0.88;
const UNCOVERED_FROM: f32 = 1.0;
const BLINK_EVERY: f32 = 4.3;
const BLINK_TIME: f32 = 0.13;

const LANTERN_AT: Vec2 = Vec2::new(0.75, -0.56);
const LANTERN_SIZE: f32 = 17.0;
const LANTERN_COLOR: LinearRgba = LinearRgba::rgb(3.0, 1.3, 0.25);

/// Draws every player and enemy that is spawned as a creature, in the colour its
/// `Sprite` has. Needs the asset server.
pub struct LooksPlugin;

impl Plugin for LooksPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "looks/grunt.png");
        embedded_asset!(app, "looks/runner.png");
        embedded_asset!(app, "looks/brute.png");
        embedded_asset!(app, "looks/spitter.png");
        embedded_asset!(app, "looks/player.png");
        embedded_asset!(app, "looks/glow.png");
        app.init_resource::<Pictures>()
            .add_observer(dress_player)
            .add_observer(dress_enemy)
            .add_systems(
                Update,
                (walk, glare)
                    .chain()
                    .after(Step::Move)
                    .run_if(in_state(Pause::Running)),
            );
    }
}

#[derive(Resource)]
struct Pictures {
    grunt: Handle<Image>,
    runner: Handle<Image>,
    brute: Handle<Image>,
    spitter: Handle<Image>,
    player: Handle<Image>,
    glow: Handle<Image>,
}

impl FromWorld for Pictures {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        Self {
            grunt: load_embedded_asset!(assets, "looks/grunt.png"),
            runner: load_embedded_asset!(assets, "looks/runner.png"),
            brute: load_embedded_asset!(assets, "looks/brute.png"),
            spitter: load_embedded_asset!(assets, "looks/spitter.png"),
            player: load_embedded_asset!(assets, "looks/player.png"),
            glow: load_embedded_asset!(assets, "looks/glow.png"),
        }
    }
}

impl Pictures {
    fn of(&self, kind: Kind) -> Handle<Image> {
        match kind {
            Kind::Grunt => &self.grunt,
            Kind::Runner => &self.runner,
            Kind::Brute => &self.brute,
            Kind::Spitter => &self.spitter,
        }
        .clone()
    }
}

#[derive(Component)]
struct Gait {
    stride: f32,
    sway: f32,
    walked: f32,
    last_at: Vec2,
    heading: Option<f32>,
}

impl Gait {
    fn new(stride: f32, sway: f32, at: Vec2) -> Self {
        Self {
            stride,
            sway,
            walked: 0.0,
            last_at: at,
            heading: None,
        }
    }

    fn walk_to(&mut self, at: Vec2) -> Vec2 {
        let moved = at - self.last_at;
        self.last_at = at;
        self.walked += moved.length();
        moved
    }

    fn turn(&mut self, towards: Vec2, most: f32) {
        if towards == Vec2::ZERO {
            return;
        }
        self.heading = Some(match self.heading {
            Some(heading) => {
                let left = Vec2::from_angle(heading).angle_to(towards);
                heading + left.clamp(-most, most)
            }
            None => towards.to_angle(),
        });
    }

    fn step(&self) -> f32 {
        STEPS[(self.walked / self.stride) as usize % STEPS.len()]
    }

    fn rotation(&self) -> Quat {
        let phase = self.walked / self.stride - 0.5;
        let sway = self.sway * (phase * FRAC_PI_2).sin();
        Quat::from_rotation_z(self.heading.unwrap_or_default() + sway)
    }
}

struct Look {
    layer: f32,
    stride: f32,
    sway: f32,
    eye_color: LinearRgba,
    eyes: &'static [EyePair],
}

struct EyePair {
    ahead: f32,
    apart: f32,
    size: [f32; 2],
}

fn look(kind: Kind) -> Look {
    match kind {
        Kind::Runner => Look {
            layer: 0.0,
            stride: 13.0,
            sway: 0.1,
            eye_color: LinearRgba::rgb(0.9, 1.6, 3.0),
            eyes: &[EyePair {
                ahead: 0.6,
                apart: 0.64,
                size: [10.0, 9.0],
            }],
        },
        Kind::Grunt => Look {
            layer: 0.1,
            stride: 20.0,
            sway: 0.16,
            eye_color: LinearRgba::rgb(1.8, 0.7, 0.08),
            eyes: &[EyePair {
                ahead: 0.4,
                apart: 0.52,
                size: [11.0, 11.0],
            }],
        },
        Kind::Spitter => Look {
            layer: 0.2,
            stride: 14.0,
            sway: 0.05,
            eye_color: LinearRgba::rgb(0.3, 2.0, 0.25),
            eyes: &[
                EyePair {
                    ahead: 0.68,
                    apart: 0.34,
                    size: [6.0, 6.0],
                },
                EyePair {
                    ahead: 0.4,
                    apart: 1.1,
                    size: [11.0, 11.0],
                },
            ],
        },
        Kind::Brute => Look {
            layer: 0.3,
            stride: 22.0,
            sway: 0.07,
            eye_color: LinearRgba::rgb(2.2, 0.05, 0.02),
            eyes: &[EyePair {
                ahead: 0.42,
                apart: 0.44,
                size: [22.0, 22.0],
            }],
        },
    }
}

#[derive(Component)]
struct Eye {
    at: Vec2,
    blink: f32,
}

fn dress_player(
    added: On<Add<Player>>,
    pictures: Res<Pictures>,
    mut players: Query<(&Radius, &mut Sprite, &mut Transform)>,
    mut commands: Commands,
) {
    let Ok((radius, mut sprite, mut transform)) = players.get_mut(added.entity) else {
        return;
    };
    sprite.image = pictures.player.clone();
    sprite.rect = Some(picture_of(0.0, radius.0));
    transform.translation.z = PLAYER_Z;
    commands
        .entity(added.entity)
        .insert(Gait::new(26.0, 0.06, transform.translation.truncate()))
        .with_child(glow(
            &pictures,
            LANTERN_AT * radius.0,
            PLAYER_Z,
            Vec2::splat(LANTERN_SIZE),
            LANTERN_COLOR,
        ));
}

fn dress_enemy(
    added: On<Add<Kind>>,
    pictures: Res<Pictures>,
    mut enemies: Query<(&Kind, &Radius, &mut Sprite, &mut Transform)>,
    mut dressed: Local<u32>,
    mut commands: Commands,
) {
    let Ok((kind, radius, mut sprite, mut transform)) = enemies.get_mut(added.entity) else {
        return;
    };
    let Look {
        layer,
        stride,
        sway,
        eye_color,
        eyes,
    } = look(*kind);
    *dressed = (*dressed + 1) % SAME_KIND_LAYERS;
    let z = layer + *dressed as f32 * ONE_ABOVE_THE_OTHER;
    sprite.image = pictures.of(*kind);
    sprite.rect = Some(picture_of(0.0, radius.0));
    transform.translation.z = z;
    let blink = added.entity.index_u32() as f32 * 0.618_034 * BLINK_EVERY;
    commands
        .entity(added.entity)
        .insert(Gait::new(stride, sway, transform.translation.truncate()))
        .with_children(|body| {
            for (pair, side) in eyes.iter().flat_map(|pair| [(pair, -0.5), (pair, 0.5)]) {
                let at = Vec2::new(pair.ahead, side * pair.apart) * radius.0;
                body.spawn((
                    Eye { at, blink },
                    glow(&pictures, at, z, pair.size.into(), eye_color),
                ));
            }
        });
}

fn glow(pictures: &Pictures, at: Vec2, body_z: f32, size: Vec2, color: LinearRgba) -> impl Bundle {
    (
        Sprite {
            image: pictures.glow.clone(),
            color: color.into(),
            custom_size: Some(size),
            ..default()
        },
        Transform::from_translation(at.extend(ABOVE_DARKNESS - body_z)),
    )
}

fn picture_of(step: f32, radius: f32) -> Rect {
    let side = 2.0 * radius * PIXELS_PER_UNIT;
    let corner = Vec2::new(step * side, 0.0);
    Rect::from_corners(corner, corner + side)
}

fn walk(
    time: Res<Time>,
    mut bodies: Query<(&mut Transform, &mut Sprite, &mut Gait, &Radius, Has<Player>)>,
) {
    let prey = bodies
        .iter()
        .find_map(|(at, .., is_player)| is_player.then(|| at.translation.truncate()));
    for (mut transform, mut sprite, mut gait, radius, is_player) in &mut bodies {
        let at = transform.translation.truncate();
        let moved = gait.walk_to(at);
        let ahead = match prey {
            Some(prey) if !is_player => prey - at,
            _ => moved,
        };
        gait.turn(ahead, TURN_SPEED * time.delta_secs());
        transform.rotation = gait.rotation();
        sprite.rect = Some(picture_of(gait.step(), radius.0));
    }
}

fn glare(
    time: Res<Time>,
    bodies: Query<(&Transform, &Radius), With<Gait>>,
    mut eyes: Query<(&Eye, &ChildOf, &mut Sprite)>,
) {
    for (eye, body, mut sprite) in &mut eyes {
        let Ok((body, _)) = bodies.get(body.parent()) else {
            continue;
        };
        let at = body.transform_point(eye.at.extend(0.0)).truncate();
        let seen = bodies
            .iter()
            .filter(|(other, _)| other.translation.z > body.translation.z)
            .map(|(other, radius)| uncovered(other.translation.truncate().distance(at), radius.0))
            .fold(1.0, f32::min);
        let is_open = (time.elapsed_secs() + eye.blink) % BLINK_EVERY > BLINK_TIME;
        sprite.color.set_alpha(if is_open { seen } else { 0.0 });
    }
}

fn uncovered(distance: f32, radius: f32) -> f32 {
    ((distance / radius - COVERED_WITHIN) / (UNCOVERED_FROM - COVERED_WITHIN)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use bevy::{
        asset::RenderAssetUsages,
        image::{CompressedImageFormats, ImageSampler, ImageType},
    };

    use super::*;
    use crate::gameplay::{
        combat::{CombatPlugin, Hit},
        enemy::{Enemy, EnemyPlugin, enemy_of_kind},
        feedback::FeedbackPlugin,
        player::PlayerPlugin,
        testing::{FRAME, playing, run_frames},
    };

    const KINDS: [Kind; 4] = [Kind::Grunt, Kind::Runner, Kind::Brute, Kind::Spitter];
    const FAR: Vec2 = Vec2::new(500.0, 0.0);

    fn image_assets(app: &mut App) {
        app.init_asset::<Image>();
    }

    fn fight() -> App {
        playing((
            AssetPlugin::default(),
            image_assets,
            CombatPlugin,
            PlayerPlugin,
            EnemyPlugin,
            FeedbackPlugin,
            LooksPlugin,
        ))
    }

    fn enemy(app: &mut App, kind: Kind, speed: f32, position: Vec2) -> Entity {
        let grunt = Enemy { speed, damage: 0.0 };
        app.world_mut()
            .spawn(enemy_of_kind(kind, grunt, 10.0, position))
            .id()
    }

    fn player(app: &mut App) -> Entity {
        app.world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap()
    }

    fn transform(app: &App, entity: Entity) -> Transform {
        *app.world().get::<Transform>(entity).unwrap()
    }

    fn facing(app: &App, entity: Entity) -> Vec2 {
        (transform(app, entity).rotation * Vec3::X).truncate()
    }

    fn step(app: &App, entity: Entity) -> Option<Rect> {
        app.world().get::<Sprite>(entity).unwrap().rect
    }

    fn eyes(app: &mut App, body: Entity) -> Vec<(Vec3, Sprite)> {
        let at = transform(app, body);
        app.world_mut()
            .query_filtered::<(&ChildOf, &Transform, &Sprite), With<Eye>>()
            .iter(app.world())
            .filter(|(parent, ..)| parent.parent() == body)
            .map(|(_, eye, sprite)| (at.transform_point(eye.translation), sprite.clone()))
            .collect()
    }

    fn open_eyes(app: &mut App, body: Entity) -> usize {
        let blink_is_over = (BLINK_TIME / FRAME) as usize + 2;
        let mut most = 0;
        for _ in 0..blink_is_over {
            run_frames(app, 1);
            let open = eyes(app, body)
                .iter()
                .filter(|(_, eye)| eye.color.alpha() > 0.0)
                .count();
            most = most.max(open);
        }
        most
    }

    fn picture(bytes: &[u8]) -> Image {
        Image::from_buffer(
            bytes,
            ImageType::Extension("png"),
            CompressedImageFormats::NONE,
            true,
            ImageSampler::Default,
            RenderAssetUsages::default(),
        )
        .unwrap()
    }

    #[test]
    fn every_step_of_every_creature_is_a_light_grey_shape_as_large_as_its_body() {
        for (bytes, radius) in [
            (include_bytes!("looks/grunt.png").as_slice(), 12.0),
            (include_bytes!("looks/runner.png").as_slice(), 9.0),
            (include_bytes!("looks/brute.png").as_slice(), 24.0),
            (include_bytes!("looks/spitter.png").as_slice(), 12.0),
            (include_bytes!("looks/player.png").as_slice(), 16.0),
        ] {
            let picture = picture(bytes);
            assert_eq!(picture.width() as f32, picture_of(2.0, radius).max.x);
            for step in [0.0, 1.0, 2.0] {
                let frame = picture_of(step, radius).as_urect();
                let mut shape = URect::EMPTY;
                let (mut light, mut texels) = (0.0, 0.0);
                for x in frame.min.x..frame.max.x {
                    for y in frame.min.y..frame.max.y {
                        let color = picture.get_color_at(x, y).unwrap().to_srgba();
                        if color.alpha > 0.5 {
                            assert!(color.red == color.green && color.green == color.blue);
                            shape = shape.union_point(UVec2::new(x, y));
                            light += color.red;
                            texels += 1.0;
                        }
                    }
                }
                assert!(light / texels > 0.7, "{}", light / texels);
                let filled = shape.size().as_vec2() / frame.size().as_vec2();
                assert!(filled.min_element() > 0.75, "{radius} {step} {filled}");
            }
        }
    }

    #[test]
    fn an_enemy_faces_the_player_wherever_it_comes_from() {
        for from in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::new(-1.0, -1.0)] {
            let mut app = fight();
            let enemy = enemy(&mut app, Kind::Grunt, 50.0, from * 300.0);
            run_frames(&mut app, 10);
            assert!(facing(&app, enemy).dot(-from.normalize()) > 0.95, "{from}");
        }
    }

    #[test]
    fn the_player_faces_where_it_last_went() {
        let mut app = fight();
        let player = player(&mut app);
        let keys = |app: &mut App, change: fn(&mut ButtonInput<KeyCode>)| {
            change(&mut app.world_mut().resource_mut::<ButtonInput<KeyCode>>());
            run_frames(app, 5);
        };
        keys(&mut app, |keys| keys.press(KeyCode::KeyA));
        assert!(facing(&app, player).dot(Vec2::NEG_X) > 0.95);
        keys(&mut app, |keys| keys.release_all());
        assert!(facing(&app, player).dot(Vec2::NEG_X) > 0.95);
        keys(&mut app, |keys| keys.press(KeyCode::KeyS));
        assert!(facing(&app, player).dot(Vec2::NEG_Y) > 0.95);
    }

    #[test]
    fn a_walking_body_goes_through_three_steps_and_a_standing_one_keeps_still() {
        for (speed, expected) in [(90.0, 3), (0.0, 1)] {
            for kind in KINDS {
                let mut app = fight();
                let enemy = enemy(&mut app, kind, speed, FAR);
                let mut seen = Vec::new();
                for _ in 0..30 {
                    run_frames(&mut app, 1);
                    let step = step(&app, enemy);
                    if !seen.contains(&step) {
                        seen.push(step);
                    }
                }
                assert_eq!(seen.len(), expected, "{kind:?}");
            }
        }
    }

    #[test]
    fn bodies_stand_still_while_paused() {
        let mut app = fight();
        let enemy = enemy(&mut app, Kind::Runner, 90.0, FAR);
        run_frames(&mut app, 3);
        app.world_mut()
            .resource_mut::<NextState<Pause>>()
            .set(Pause::Paused);
        run_frames(&mut app, 1);
        let before = (transform(&app, enemy), step(&app, enemy));
        run_frames(&mut app, 20);
        assert_eq!((transform(&app, enemy), step(&app, enemy)), before);
    }

    #[test]
    fn eyes_look_ahead_and_the_dark_does_not_dim_them() {
        for kind in KINDS {
            let mut app = fight();
            let enemy = enemy(&mut app, kind, 0.0, FAR);
            assert!(open_eyes(&mut app, enemy) >= 2, "{kind:?}");
            for (at, _) in eyes(&mut app, enemy) {
                assert!(at.x < FAR.x, "{kind:?}");
                assert!((at.z - ABOVE_DARKNESS).abs() < 0.001, "{kind:?}");
            }
        }
    }

    #[test]
    fn every_kind_has_eyes_of_its_own_colour() {
        let mut app = fight();
        let colors = KINDS.map(|kind| {
            let enemy = enemy(&mut app, kind, 0.0, FAR);
            eyes(&mut app, enemy)[0].1.color
        });
        for (index, color) in colors.iter().enumerate() {
            assert!(!colors[..index].contains(color), "{:?}", KINDS[index]);
        }
    }

    #[test]
    fn eyes_do_not_shine_through_whoever_stands_in_front() {
        let mut app = fight();
        let behind_player = enemy(&mut app, Kind::Runner, 0.0, Vec2::ZERO);
        let behind_brute = enemy(&mut app, Kind::Grunt, 0.0, FAR);
        let brute = enemy(&mut app, Kind::Brute, 0.0, FAR);
        app.world_mut().entity_mut(brute).remove::<Enemy>();
        assert_eq!(open_eyes(&mut app, behind_player), 0);
        assert_eq!(open_eyes(&mut app, behind_brute), 0);
        assert_eq!(open_eyes(&mut app, brute), 2);
        app.world_mut().despawn(brute);
        assert_eq!(open_eyes(&mut app, behind_brute), 2);
    }

    #[test]
    fn the_player_is_drawn_above_every_enemy() {
        let mut app = fight();
        let player = player(&mut app);
        let player_z = transform(&app, player).translation.z;
        for _ in 0..SAME_KIND_LAYERS {
            for kind in KINDS {
                let enemy = enemy(&mut app, kind, 0.0, FAR);
                assert!(transform(&app, enemy).translation.z < player_z);
            }
        }
    }

    #[test]
    fn a_killed_enemy_flashes_white_in_its_own_shape() {
        let mut app = fight();
        let entity = enemy(&mut app, Kind::Brute, 0.0, FAR);
        run_frames(&mut app, 1);
        let body = app.world().get::<Sprite>(entity).unwrap().clone();
        app.world_mut().trigger(Hit {
            entity,
            damage: 100.0,
        });
        app.world_mut().flush();
        let left = app
            .world_mut()
            .query::<&Sprite>()
            .iter(app.world())
            .find(|sprite| sprite.image == body.image)
            .unwrap();
        assert_eq!(left.color, Color::WHITE);
        assert_eq!((left.rect, left.custom_size), (body.rect, body.custom_size));
    }
}
