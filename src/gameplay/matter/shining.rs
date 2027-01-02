//! The light that burning grains give, gathered into few lights however much burns.

use bevy::{platform::collections::HashMap, prelude::*};

use super::Grains;
use crate::{
    gameplay::{Step, light::Light},
    screens::Screen,
};

const MOST_LIGHTS: usize = 24;
const BLOCK: f32 = 90.0;
const COLOR: LinearRgba = LinearRgba::rgb(1.9, 0.62, 0.08);
const FLICKER: f32 = 0.35;
const LEAST_REACH: f32 = 90.0;
const MOST_REACH: f32 = 230.0;
const GRAINS_OF_A_FULL_LIGHT: f32 = 160.0;
const CHANGES_PER_SECOND: f32 = 7.0;
const TOO_FAINT: f32 = 0.02;

pub fn shine(app: &mut App) {
    app.add_systems(
        Update,
        light_fires
            .after(Step::Collide)
            .run_if(in_state(Screen::Gameplay)),
    );
}

#[derive(Component)]
struct FireLight {
    block: IVec2,
    strength: f32,
}

struct Blaze {
    at: Vec2,
    grains: f32,
}

fn light_fires(
    time: Res<Time>,
    grains: Res<Grains>,
    mut lights: Query<(Entity, &mut FireLight, &mut Light, &mut Transform)>,
    mut commands: Commands,
) {
    let mut blazes = blazes(grains.burning().map(|(at, _)| at));
    let nearer = 1.0 - (-CHANGES_PER_SECOND * time.delta_secs()).exp();
    let mut burning = 0;
    for (entity, mut fire, mut light, mut transform) in &mut lights {
        let blaze = blazes.remove(&fire.block);
        let goal = blaze.as_ref().map_or(0.0, |it| strength(it.grains));
        fire.strength += (goal - fire.strength) * nearer;
        if let Some(blaze) = blaze {
            let at = transform.translation.truncate().lerp(blaze.at, nearer);
            transform.translation = at.extend(0.0);
        } else if fire.strength < TOO_FAINT {
            commands.entity(entity).despawn();
            continue;
        }
        *light = light_of(fire.strength);
        burning += 1;
    }
    let mut new: Vec<_> = blazes.into_iter().collect();
    new.sort_by(|(_, a), (_, b)| b.grains.total_cmp(&a.grains));
    for (block, blaze) in new.into_iter().take(MOST_LIGHTS.saturating_sub(burning)) {
        let strength = strength(blaze.grains) * nearer;
        commands.spawn((
            DespawnOnExit(Screen::Gameplay),
            FireLight { block, strength },
            light_of(strength),
            Transform::from_translation(blaze.at.extend(0.0)),
        ));
    }
}

fn blazes(burning: impl Iterator<Item = Vec2>) -> HashMap<IVec2, Blaze> {
    let mut blazes: HashMap<IVec2, Blaze> = HashMap::default();
    for at in burning {
        let block = (at / BLOCK).floor().as_ivec2();
        let blaze = blazes.entry(block).or_insert(Blaze { at, grains: 0.0 });
        blaze.grains += 1.0;
        blaze.at += (at - blaze.at) / blaze.grains;
    }
    blazes
}

fn strength(grains: f32) -> f32 {
    (grains / GRAINS_OF_A_FULL_LIGHT).min(1.0).sqrt()
}

fn light_of(strength: f32) -> Light {
    Light {
        color: COLOR * strength,
        radius: LEAST_REACH.lerp(MOST_REACH, strength),
        flicker: FLICKER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        matter::{Glowing, Grain, Matter, lying},
        testing::{playing, run_frames},
    };

    fn lit_fight() -> App {
        playing((shine, |app: &mut App| {
            app.init_resource::<Grains>();
        }))
    }

    fn set_on_fire(grains: &mut Grains, corner: IVec2, size: IVec2) {
        for y in 0..size.y {
            for x in 0..size.x {
                let cell = corner + IVec2::new(x, y);
                let matter = Matter::Fire;
                grains.lying.grow(Grain { matter, shade: 0 }, cell);
                grains.glowing.push(Glowing {
                    cell,
                    matter,
                    heat: 1.0,
                });
            }
        }
    }

    fn lights(app: &mut App) -> Vec<(Vec2, Light)> {
        let mut lights = app.world_mut().query::<(&Transform, &Light)>();
        lights
            .iter(app.world())
            .map(|(at, light)| (at.translation.truncate(), *light))
            .collect()
    }

    #[test]
    fn a_fire_gives_light_where_it_burns_until_it_is_out() {
        let mut app = lit_fight();
        let corner = IVec2::new(50, 20);
        set_on_fire(
            &mut app.world_mut().resource_mut::<Grains>(),
            corner,
            IVec2::splat(10),
        );
        run_frames(&mut app, 20);
        let shining = lights(&mut app);
        assert!(!shining.is_empty());
        for (at, light) in shining {
            assert!(at.distance(lying::centre_of(corner + 5)) < 20.0);
            assert!(light.radius > LEAST_REACH);
            assert!(light.color.red > 0.5);
        }
        app.world_mut().resource_mut::<Grains>().clear();
        run_frames(&mut app, 20);
        assert!(lights(&mut app).is_empty());
    }

    #[test]
    fn however_much_burns_there_are_few_lights() {
        let mut app = lit_fight();
        let mut grains = app.world_mut().resource_mut::<Grains>();
        for block in 0..100 {
            let at = IVec2::new(block % 10, block / 10) * 50;
            set_on_fire(&mut grains, at, IVec2::splat(3));
        }
        run_frames(&mut app, 5);
        let count = lights(&mut app).len();
        assert_eq!(count, MOST_LIGHTS);
    }
}
