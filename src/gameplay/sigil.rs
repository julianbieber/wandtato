//! How the menus and readouts tell spells apart: each one has a colour and a symbol of
//! its own.

use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    image::{CompressedImageFormats, ImageSampler, ImageType},
    prelude::*,
};

use super::spell::Spell;
use crate::theme::COFFIN;

const SHEET: Handle<Image> = uuid_handle!("dc18b865-05fe-465f-af24-2f8cd2b397a7");
const SHEET_BYTES: &[u8] = include_bytes!("looks/sigils.png");
const TEXELS: f32 = 32.0;
const TINT: f32 = 0.16;

/// Makes the symbols visible. Needs the image assets.
pub struct SigilPlugin;

impl Plugin for SigilPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .insert(SHEET.id(), sheet())
            .expect("a fixed id takes any asset");
    }
}

fn sheet() -> Image {
    Image::from_buffer(
        SHEET_BYTES,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::linear(),
        RenderAssetUsages::RENDER_WORLD,
    )
    .expect("the symbols are a valid picture")
}

/// The symbol of `spell` in its colour, filling the node it is put on.
pub fn sigil(spell: Spell) -> ImageNode {
    ImageNode {
        image: SHEET,
        color: color(spell),
        rect: Some(place(spell)),
        ..default()
    }
}

pub fn color(spell: Spell) -> Color {
    match spell {
        Spell::Spark => Color::srgb(1.0, 0.85, 0.42),
        Spell::Bomb => Color::srgb(1.0, 0.56, 0.24),
        Spell::OilFlask => Color::srgb(0.72, 0.56, 0.3),
        Spell::WaterFlask => Color::srgb(0.36, 0.56, 1.0),
        Spell::FrostShard => Color::srgb(0.9, 0.98, 1.0),
        Spell::Lightning => Color::srgb(1.0, 1.0, 0.25),
        Spell::Gust => Color::srgb(0.6, 0.95, 1.0),
        Spell::DoubleCast => Color::srgb(0.47, 0.71, 0.92),
        Spell::TripleCast => Color::srgb(0.3, 0.82, 0.78),
        Spell::DamageUp => Color::srgb(0.93, 0.36, 0.3),
        Spell::Bounce => Color::srgb(0.58, 0.77, 0.45),
        Spell::Pierce => Color::srgb(0.84, 0.85, 0.88),
        Spell::Homing => Color::srgb(0.97, 0.55, 0.76),
        Spell::FireTrail => Color::srgb(0.98, 0.28, 0.52),
        Spell::TriggerSpark => Color::srgb(0.74, 0.55, 0.93),
    }
}

/// The surface to show `color` on: nearly black, with a breath of it.
pub fn shade(color: Color) -> Color {
    COFFIN.mix(&color, TINT)
}

fn place(spell: Spell) -> Rect {
    let column = match spell {
        Spell::Spark => 0.0,
        Spell::Bomb => 1.0,
        Spell::DoubleCast => 2.0,
        Spell::DamageUp => 3.0,
        Spell::Bounce => 4.0,
        Spell::TriggerSpark => 5.0,
        Spell::Pierce => 6.0,
        Spell::Homing => 7.0,
        Spell::TripleCast => 8.0,
        Spell::OilFlask => 9.0,
        Spell::FireTrail => 10.0,
        Spell::Gust => 11.0,
        Spell::WaterFlask => 12.0,
        Spell::FrostShard => 13.0,
        Spell::Lightning => 14.0,
    };
    let corner = Vec2::new(column * TEXELS, 0.0);
    Rect::from_corners(corner, corner + TEXELS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{BONE, contrast};

    fn shape(spell: Spell) -> Vec<bool> {
        let sheet = sheet();
        let area = place(spell).as_urect();
        (area.min.y..area.max.y)
            .flat_map(|y| (area.min.x..area.max.x).map(move |x| (x, y)))
            .map(|(x, y)| sheet.get_color_at(x, y).unwrap().alpha() > 0.5)
            .collect()
    }

    fn pairs() -> impl Iterator<Item = (Spell, Spell)> {
        Spell::ALL
            .into_iter()
            .enumerate()
            .flat_map(|(index, one)| Spell::ALL[..index].iter().map(move |other| (one, *other)))
    }

    #[test]
    fn no_two_spells_have_symbols_of_a_similar_shape() {
        for (one, other) in pairs() {
            let [one_shape, other_shape] = [one, other].map(shape);
            let count = |both: fn(bool, bool) -> bool| {
                let texels = one_shape.iter().zip(&other_shape);
                texels.filter(|(a, b)| both(**a, **b)).count() as f32
            };
            let shared = count(|a, b| a && b) / count(|a, b| a || b);
            assert!(shared < 0.5, "{one:?} and {other:?} share {shared}");
        }
    }

    #[test]
    fn no_two_spells_have_a_similar_color() {
        for (one, other) in pairs() {
            let [a, b] = [one, other].map(|spell| Oklaba::from(color(spell)).to_vec3());
            assert!(a.distance(b) > 0.08, "{one:?} and {other:?}");
        }
    }

    #[test]
    fn a_name_and_a_symbol_can_be_read_on_the_shade_of_their_spell() {
        for spell in Spell::ALL {
            let shade = shade(color(spell));
            assert!(contrast(BONE, shade) >= 7.0, "{spell:?}");
            assert!(contrast(color(spell), shade) >= 4.5, "{spell:?}");
        }
    }
}
