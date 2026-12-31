//! The colours and typefaces every screen of the game shares, and the widgets that carry
//! them.

use bevy::{
    asset::uuid_handle,
    feathers::{
        controls::FeathersButton,
        dark_theme::create_dark_theme,
        font_styles::InheritableFont,
        theme::{SemanticToken, ThemeBorderColor, ThemeProps, UiTheme},
        tokens::{self, semantic},
    },
    prelude::*,
    text::FontSourceTemplate,
};

use crate::tooltip::{
    TooltipStyle,
    style::{
        TOOLTIP_BG, TOOLTIP_BORDER, TOOLTIP_REF, TOOLTIP_REF_HOVER, TOOLTIP_TEXT, TOOLTIP_TITLE,
    },
};

/// What lies behind everything.
pub const NIGHT: Color = Color::srgb(0.027, 0.02, 0.02);
/// The surface of a panel.
pub const COFFIN: Color = Color::srgb(0.055, 0.041, 0.039);
/// A hollow in a panel in which something can lie.
pub const HOLLOW: Color = Color::srgb(0.024, 0.018, 0.018);
/// Text that is to be read.
pub const BONE: Color = Color::srgb(0.88, 0.82, 0.7);
/// Text that matters less, or not now.
pub const ASH: Color = Color::srgb(0.6, 0.55, 0.48);
/// Edges.
pub const DRIED_BLOOD: Color = Color::srgb(0.42, 0.1, 0.075);
/// Prices, and whatever else is about gold.
pub const OLD_GOLD: Color = Color::srgb(0.93, 0.72, 0.34);

const CLOT: Color = Color::srgb(0.21, 0.05, 0.042);
const CLOT_HOVER: Color = Color::srgb(0.36, 0.075, 0.058);
const CLOT_PRESSED: Color = Color::srgb(0.5, 0.1, 0.07);
const CLOT_DISABLED: Color = Color::srgb(0.095, 0.07, 0.066);
const EMBER: Color = Color::srgb(0.95, 0.5, 0.36);
const EMBER_HOVER: Color = Color::srgb(1.0, 0.72, 0.55);

/// The typeface of headings. All other text is drawn in the default font.
pub const HEADING_FONT: Handle<Font> = uuid_handle!("7ecc5a66-ad32-476d-8b72-afbfa78bcbe1");

const LINK: SemanticToken = SemanticToken::new_static("text.link");
const LINK_HOVER: SemanticToken = SemanticToken::new_static("text.link.hover");

/// Makes the game's typeface the default font and its colours the theme of all widgets
/// and tooltips. Add it after the plugins of the engine
/// and before those of the game.
pub struct ThemePlugin;

impl Plugin for ThemePlugin {
    fn build(&self, app: &mut App) {
        let mut fonts = app.world_mut().resource_mut::<Assets<Font>>();
        for (id, bytes) in [
            (
                AssetId::default(),
                include_bytes!("theme/Grenze-Regular.ttf").to_vec(),
            ),
            (
                HEADING_FONT.id(),
                include_bytes!("theme/GrenzeGotisch-SemiBold.ttf").to_vec(),
            ),
        ] {
            fonts
                .insert(id, Font::from_bytes(bytes))
                .expect("a fixed id takes any asset");
        }
        app.insert_resource(ClearColor(NIGHT))
            .insert_resource(UiTheme(colors()))
            .insert_resource(TooltipStyle {
                title_font_size: 20.0,
                body_font_size: 17.0,
                border: px(1),
                ..default()
            });
    }
}

fn colors() -> ThemeProps {
    let mut theme = create_dark_theme();
    theme.semantic_overrides.clear();
    theme.semantic_base.extend([
        (semantic::SURFACE_WINDOW, COFFIN),
        (semantic::BORDER_DEFAULT, DRIED_BLOOD),
        (semantic::TEXT_DEFAULT, BONE),
        (semantic::TEXT_DIM, ASH),
        (semantic::TEXT_DISABLED, ASH),
        (semantic::TEXT_ON_ACCENT, BONE),
        (semantic::FILL_SOLID_DEFAULT, CLOT),
        (semantic::FILL_SOLID_HOVER, CLOT_HOVER),
        (semantic::FILL_SOLID_PRESSED, CLOT_PRESSED),
        (semantic::FILL_SOLID_DISABLED, CLOT_DISABLED),
        (semantic::FOCUS_RING, EMBER),
        (LINK, EMBER),
        (LINK_HOVER, EMBER_HOVER),
    ]);
    theme.token_assignments.extend([
        (TOOLTIP_BG, semantic::SURFACE_WINDOW),
        (TOOLTIP_BORDER, semantic::BORDER_DEFAULT),
        (TOOLTIP_TITLE, semantic::TEXT_DEFAULT),
        (TOOLTIP_TEXT, semantic::TEXT_DEFAULT),
        (TOOLTIP_REF, LINK),
        (TOOLTIP_REF_HOVER, LINK_HOVER),
    ]);
    theme
}

/// A button showing `caption`, whose texts need `ThemedText` to look like it.
pub fn button(caption: impl SceneList) -> impl Scene {
    let caption: Box<dyn SceneList> = Box::new(caption);
    bsn! {
        @FeathersButton { @caption: {caption} }
        Node { border: UiRect::all(px(1)) }
        ThemeBorderColor(tokens::DIALOG_BORDER)
        InheritableFont {
            font: {Handle::<Font>::default()},
            font_size: FontSize::Px(16.0),
        }
    }
}

/// The title of a screen or panel, `size` pixels high.
pub fn heading(text: &'static str, size: f32) -> impl Scene {
    bsn! {
        Text({text})
        TextFont {
            font: {FontSourceTemplate::Handle(HEADING_FONT.into())},
            font_size: FontSize::Px({size}),
        }
        TextColor({BONE})
    }
}

/// How well `ink` can be read on `ground`, from 1 for not at all to 21. Small text needs
/// 4.5.
#[cfg(test)]
pub fn contrast(ink: Color, ground: Color) -> f32 {
    let [ink, ground] = [ink, ground].map(|color| {
        let light = color.to_linear();
        0.2126 * light.red + 0.7152 * light.green + 0.0722 * light.blue + 0.05
    });
    ink.max(ground) / ink.min(ground)
}

#[cfg(test)]
mod tests {
    use bevy::feathers::theme::ThemeToken;

    use super::*;

    #[test]
    fn every_text_of_the_theme_can_be_read_on_what_lies_beneath_it() {
        let theme = colors();
        let pairs: [(ThemeToken, ThemeToken); 9] = [
            (tokens::BUTTON_TEXT, tokens::BUTTON_BG),
            (tokens::BUTTON_TEXT, tokens::BUTTON_BG_HOVER),
            (tokens::BUTTON_TEXT, tokens::BUTTON_BG_PRESSED),
            (tokens::BUTTON_TEXT_DISABLED, tokens::BUTTON_BG_DISABLED),
            (tokens::TEXT_MAIN, tokens::WINDOW_BG),
            (TOOLTIP_TITLE, TOOLTIP_BG),
            (TOOLTIP_TEXT, TOOLTIP_BG),
            (TOOLTIP_REF, TOOLTIP_BG),
            (TOOLTIP_REF_HOVER, TOOLTIP_BG),
        ];
        for (ink, ground) in pairs {
            let contrast = contrast(theme.color(&ink), theme.color(&ground));
            assert!(contrast >= 4.5, "{ink} on {ground}: {contrast}");
        }
    }

    #[test]
    fn a_button_shows_whether_it_is_pointed_at_pressed_or_disabled() {
        let theme = colors();
        let mut looks = [
            tokens::BUTTON_BG,
            tokens::BUTTON_BG_HOVER,
            tokens::BUTTON_BG_PRESSED,
            tokens::BUTTON_BG_DISABLED,
        ]
        .map(|token| theme.color(&token).luminance());
        looks.sort_by(f32::total_cmp);
        assert!(looks.windows(2).all(|pair| pair[1] > 1.2 * pair[0]));
    }
}
