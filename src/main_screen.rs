//! The screens outside gameplay: the main menu, and the help page with its glossary.

use bevy::{
    asset::embedded_asset,
    camera::ScalingMode,
    feathers::{
        font_styles::InheritableFont,
        theme::{ThemeBackgroundColor, ThemedText},
        tokens,
    },
    input_focus::AutoFocus,
    prelude::*,
    ui_widgets::Activate,
};

use crate::{
    escape::{self, EscapeLayer, EscapePressed, EscapePriority},
    gameplay::PICTURE,
    screens::Screen,
    theme::{ASH, NIGHT, button, heading},
    tooltip::{RegisterTooltip, Tooltip, TooltipContent, render_content},
};

const NAME: &str = "Wandtato";
const NAME_SIZE: f32 = 96.0;
const MENU_TOP: Val = Val::Percent(11.0);
const BUTTON_SIZE: Vec2 = Vec2::new(220.0, 36.0);
const CAPTION_SIZE: f32 = 20.0;
const CAN_QUIT: bool = cfg!(not(target_family = "wasm"));

const GROUND: &str = "embedded://wandtato/main_screen/ground.png";
const GROUND_SHAPE: f32 = 16.0 / 9.0;
const FLICKER: f32 = 0.22;

const HELP: [(&str, &str); 9] = [
    (
        "The night",
        "You are alone in the dark with a lantern, and things come for its light. Some \
         want to touch you, some spit from afar. At zero health you die, and nothing you \
         gathered is kept. Survive ten waves to win, or kill the boss who waits in the \
         tenth.",
    ),
    (
        "You",
        "Move with W A S D or the arrow keys. That is all your hands have to do: your \
         [[wand|wands]] fire by themselves, at the nearest thing they can hit.",
    ),
    (
        "The rooms",
        "Every wave is fought in another maze of rooms, with more rooms each time. Rock \
         stops you, them and everything that flies. They know the way to you: meet them in \
         an opening. At the end of some dead ends lies a guarded pile of gold. The map in the \
         corner shows where you have been, and openings you have not taken are bright.",
    ),
    (
        "Fire and water",
        "Dead grass burns, and so do the slime that spitters leave and the oil from a flask, \
         which burns hottest. An explosion or a glowing ember sets it alight, and the fire \
         runs on until only ash is left. It hurts everything that stands in it, you included. \
         Let them follow you around it. Water, which is blue and comes from a flask, puts fire \
         out and lets none across. They wade through it at half their speed, and you do not.",
    ),
    (
        "Ice, lightning and steam",
        "A Frost shard turns water to ice. Whoever stands in it is held for a moment, all but \
         the boss, and they slide on it afterwards. Lightning that meets water, but not ice, hurts \
         all of them in the same puddle. Where fire, embers or an explosion meet water or ice, \
         both are gone and steam rises. It hurts them, and no spitter spits through it. None of \
         this harms you.",
    ),
    (
        "Cast order",
        "Spells sit in the slots of a wand and are cast from left to right. After the last \
         one the wand [[recharge|recharges]] and begins again at the left. Empty slots are \
         skipped. Every spell costs [[mana]].",
    ),
    (
        "Spells that need others",
        "A [[projectile]] does harm on its own. A [[modifier]], a [[multicast]] and a \
         [[trigger]] work on what stands to their right, so the same spells in another \
         order make another wand.",
    ),
    (
        "Gold and the shop",
        "Most of the dead drop gold. Walk over it before the wave ends, or it is lost. Between waves \
         your wounds close, and gold buys spells, wands and [[item|items]]. A bought spell \
         lies in your [[bag]]: drag it into a wand, or it is never cast. Selling a spell \
         gives back half its price in gold.",
    ),
    (
        "Escape",
        "In a wave, Escape pauses, and pressed again resumes. Between waves it does nothing: \
         use the buttons there. When the run is over, or on this page, it leads back to the \
         main menu.",
    ),
];

const GLOSSARY: [(&str, &str, &str); 9] = [
    (
        "wand",
        "Wand",
        "Holds spells in its slots and casts them for you. You can carry three, and all of \
         them fire. A bought wand comes empty.",
    ),
    (
        "recharge",
        "Recharge",
        "The long pause after the last spell in a wand. Between the casts before it there is \
         only the shorter cast delay.",
    ),
    (
        "mana",
        "Mana",
        "What a wand pays for its spells. Each wand has its own, and it refills through the \
         fight. A wand that runs short falls silent until it has enough.",
    ),
    (
        "projectile",
        "Projectile",
        "A spell that flies at the enemy. Spark is fast and weak. Bomb is slow, and its \
         explosion hurts every enemy around the hit. Oil flask hardly hurts, but what it \
         spills burns. Water flask hardly hurts either: its puddle puts out fire and slows who \
         follows you. Frost shard is weak, but freezes the puddles it flies into. Lightning is \
         fast and hurts one enemy, or all that stand in the puddle it meets. Gust hurts nobody: \
         it blows the ground around you free and throws all but the heaviest enemies back.",
    ),
    (
        "modifier",
        "Modifier",
        "Changes the next [[projectile]] to its right. Damage up makes it hit harder, Bounce \
         makes it ricochet, Pierce sends it through three enemies, Homing turns it \
         towards the nearest one, and Fire trail drops embers behind it, which set oil, slime \
         and dead grass alight. With no projectile after it, it is wasted.",
    ),
    (
        "multicast",
        "Multicast",
        "Casts several spells at once. Double cast takes the next two to its right and \
         releases them together, Triple cast the next three.",
    ),
    (
        "trigger",
        "Trigger",
        "A [[projectile]] that carries the next spell to its right and casts it where it hits \
         an enemy or a wall. Trigger spark before Bomb: the bomb goes off where the spark strikes.",
    ),
    (
        "item",
        "Item",
        "Makes your body stronger, at once and until the run ends: more health, more speed or \
         a longer reach for gold.",
    ),
    (
        "bag",
        "Bag",
        "Holds the spells that are in no wand. When it is full, you cannot buy another spell \
         until you sell one or move one into a wand.",
    ),
];

/// Spawns the main menu on entering `Screen::Main` and the help page on entering
/// `Screen::Help`, and registers the tooltips both show. Escape leaves
/// the help page only when `EscapePlugin` is also added.
pub struct MainScreenPlugin;

impl Plugin for MainScreenPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "main_screen/ground.png");
        for (key, title, text) in GLOSSARY {
            app.register_tooltip(key, TooltipContent::new(text).with_title(title));
        }
        app.register_tooltip(
            "help",
            TooltipContent::new("What hunts you, and what you have against it."),
        );
        app.add_systems(Startup, setup_camera);
        app.add_systems(OnEnter(Screen::Main), setup_ui);
        app.add_systems(OnEnter(Screen::Help), setup_help);
        app.add_systems(Update, flicker);
    }
}

fn setup_camera(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::AutoMin {
                min_width: PICTURE.x,
                min_height: PICTURE.y,
            },
            ..OrthographicProjection::default_2d()
        }),
    ));
}

fn setup_ui(mut commands: Commands) {
    commands.spawn_scene(main_root(CAN_QUIT));
}

fn main_root(can_quit: bool) -> impl Scene {
    let quit_button: Vec<_> = can_quit.then(quit_button).into_iter().collect();
    bsn! {
        DespawnOnExit<Screen>(Screen::Main)
        Node {
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            overflow: Overflow::clip(),
        }
        BackgroundColor({NIGHT})
        Children[
            @lit_ground()
            --
            Node {
                position_type: PositionType::Absolute,
                top: {MENU_TOP},
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(10),
            }
            Children[
                @heading(NAME, NAME_SIZE)
                --
                @menu_button("Play!")
                on(go_to_play)
                --
                @menu_button("Help")
                on(go_to_help)
                Tooltip::Key("help")
                --
                {quit_button}
            ]
        ]
    }
}

fn menu_button(caption: &'static str) -> impl Scene {
    bsn! {
        @button(bsn_list! { Text({caption}) ThemedText })
        Node { width: px(BUTTON_SIZE.x), height: px(BUTTON_SIZE.y) }
        InheritableFont { font_size: FontSize::Px(CAPTION_SIZE) }
        AutoFocus
    }
}

#[derive(Component, Default, Clone)]
struct LitGround;

fn lit_ground() -> impl Scene {
    bsn! {
        LitGround
        Node {
            position_type: PositionType::Absolute,
            top: percent(50),
            width: percent(100),
            aspect_ratio: {Some(GROUND_SHAPE)},
        }
        UiTransform { translation: Val2::percent(0.0, -50.0) }
        ImageNode { image: GROUND }
    }
}

fn flicker(time: Res<Time>, mut ground: Query<&mut ImageNode, With<LitGround>>) {
    for mut image in &mut ground {
        image.color = LinearRgba::gray(brightness(time.elapsed_secs())).into();
    }
}

fn brightness(seconds: f32) -> f32 {
    let wave = (seconds * 7.3).sin() + (seconds * 12.7).sin() + (seconds * 23.9).sin();
    1.0 - FLICKER * (0.5 + wave / 6.0)
}

fn quit_button() -> impl Scene {
    bsn! {
        @menu_button("Quit")
        on(quit)
    }
}

fn go_to_help(_: On<Activate>, mut next: ResMut<NextState<Screen>>) {
    next.set(Screen::Help);
}

fn go_to_play(_: On<Activate>, mut next: ResMut<NextState<Screen>>) {
    next.set(Screen::Gameplay);
}

fn setup_help(mut commands: Commands) {
    let root = commands
        .spawn((
            DespawnOnExit(Screen::Help),
            EscapeLayer,
            EscapePriority(escape::SCREEN),
            Node {
                width: percent(100),
                height: percent(100),
                padding: UiRect::all(px(24)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: px(32),
                ..default()
            },
            ThemeBackgroundColor(tokens::WINDOW_BG),
        ))
        .observe(back_to_main)
        .id();
    commands.spawn((
        Text::new("Click a highlighted word to learn what it means. Escape closes it again."),
        TextFont::from_font_size(17.0),
        TextColor(ASH),
        ChildOf(root),
    ));
    let sections = commands
        .spawn((
            Node {
                display: Display::Grid,
                grid_template_columns: RepeatedGridTrack::px(3, 320.0),
                column_gap: px(48),
                row_gap: px(32),
                ..default()
            },
            ChildOf(root),
        ))
        .id();
    for (title, text) in HELP {
        commands
            .spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(8),
                    ..default()
                },
                ChildOf(sections),
            ))
            .queue(render_content(TooltipContent::new(text).with_title(title)));
    }
}

fn back_to_main(_: On<EscapePressed>, mut next: ResMut<NextState<Screen>>) {
    next.set(Screen::Main);
}

fn quit(_: On<Activate>, mut commands: Commands) {
    commands.write_message(AppExit::Success);
}

#[cfg(test)]
mod tests {
    use bevy::{asset::AssetPlugin, scene::ScenePlugin, state::app::StatesPlugin};

    use super::*;
    use crate::{
        escape::{EscapePlugin, press_escape},
        theme::{BONE, DRIED_BLOOD, HOLLOW, OLD_GOLD},
        tooltip::TooltipRegistry,
    };

    fn showing(screen: Screen) -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            ScenePlugin,
            StatesPlugin,
            EscapePlugin,
            MainScreenPlugin,
        ))
        .init_asset::<Font>()
        .init_asset::<Image>()
        .insert_state(screen);
        app.update();
        app
    }

    #[test]
    fn the_main_menu_shows_the_name_of_the_game() {
        let mut app = showing(Screen::Main);
        let mut texts = app.world_mut().query::<&Text>();
        assert!(texts.iter(app.world()).any(|text| text.0 == NAME));
    }

    #[test]
    fn the_light_behind_the_menu_flickers_but_never_goes_out() {
        let seen: Vec<f32> = (0..600)
            .map(|frame| brightness(frame as f32 / 60.0))
            .collect();
        let darkest = seen.iter().copied().fold(f32::MAX, f32::min);
        let brightest = seen.iter().copied().fold(f32::MIN, f32::max);
        assert!((0.75..0.85).contains(&darkest), "{darkest}");
        assert!((0.95..=1.0).contains(&brightest), "{brightest}");
    }

    #[test]
    fn the_main_menu_lies_over_a_lit_piece_of_ground() {
        let mut app = showing(Screen::Main);
        app.update();
        let mut grounds = app
            .world_mut()
            .query_filtered::<(&ImageNode, &ChildOf), With<LitGround>>();
        let (image, menu) = grounds.single(app.world()).unwrap();
        assert!(image.color.to_linear().red < 1.0);
        let first = app.world().get::<Children>(menu.parent()).unwrap()[0];
        assert!(app.world().get::<LitGround>(first).is_some());
    }

    fn texts_of_a_menu(can_quit: bool) -> Vec<String> {
        let mut app = showing(Screen::Help);
        let menu = app
            .world_mut()
            .spawn_scene(main_root(can_quit))
            .unwrap()
            .id();
        let world = app.world_mut();
        let mut children = world.query::<&Children>();
        let mut texts = world.query::<&Text>();
        children
            .query(world)
            .iter_descendants_depth_first(menu)
            .filter_map(|entity| texts.get(world, entity).ok())
            .map(|text| text.0.clone())
            .collect()
    }

    #[test]
    fn a_menu_that_cannot_quit_offers_only_play_and_help() {
        assert_eq!(texts_of_a_menu(false), [NAME, "Play!", "Help"]);
    }

    #[test]
    fn a_menu_that_can_quit_offers_it_last() {
        assert_eq!(texts_of_a_menu(true), [NAME, "Play!", "Help", "Quit"]);
    }

    #[test]
    fn the_buttons_of_the_menu_are_equally_wide_and_leave_most_of_the_scene_free() {
        let mut app = showing(Screen::Main);
        let mut buttons = app
            .world_mut()
            .query_filtered::<&Node, With<bevy::ui_widgets::Button>>();
        let widths: Vec<_> = buttons.iter(app.world()).map(|node| node.width).collect();
        assert_eq!(widths, vec![px(BUTTON_SIZE.x); 3]);
        const { assert!(BUTTON_SIZE.x < PICTURE.x / 4.0) };
    }

    #[test]
    fn the_loading_page_shows_the_name_where_the_menu_will_in_the_colours_of_the_game() {
        let page = include_str!("../web/index.html");
        let Val::Percent(top) = MENU_TOP else {
            panic!("the page places the name by a share of the picture");
        };
        let colour = |name: &str, colour: Color| {
            format!("--{name}: {};", colour.to_srgba().to_hex().to_lowercase())
        };
        for expected in [
            format!("<h1>{NAME}</h1>"),
            format!("--name-size: {NAME_SIZE};"),
            format!("--name-top: {};", top / 100.0),
            format!("--picture-width: {};", PICTURE.x),
            format!("--picture-height: {};", PICTURE.y),
            colour("night", NIGHT),
            colour("hollow", HOLLOW),
            colour("bone", BONE),
            colour("dried-blood", DRIED_BLOOD),
            colour("old-gold", OLD_GOLD),
        ] {
            assert!(page.contains(&expected), "the page lacks `{expected}`");
        }
    }

    #[test]
    fn only_the_web_build_cannot_quit() {
        assert_eq!(CAN_QUIT, !cfg!(target_arch = "wasm32"));
    }

    #[test]
    fn every_term_the_help_mentions_is_explained() {
        let app = showing(Screen::Help);
        let registry = app.world().resource::<TooltipRegistry>();
        let texts = HELP
            .iter()
            .map(|(_, text)| text)
            .chain(GLOSSARY.iter().map(|(.., text)| text));
        for text in texts {
            for key in TooltipContent::new(text)
                .body
                .iter()
                .filter_map(|span| span.key.as_deref())
            {
                assert!(registry.get(key).is_some(), "`{key}` is not explained");
            }
        }
    }

    #[test]
    fn every_explained_term_is_mentioned_on_the_help_page() {
        for (key, ..) in GLOSSARY {
            assert!(
                HELP.iter().any(|(_, text)| TooltipContent::new(text)
                    .body
                    .iter()
                    .any(|span| span.key.as_deref() == Some(key))),
                "nothing leads to `{key}`"
            );
        }
    }

    #[test]
    fn escape_leads_from_the_help_page_back_to_the_main_menu() {
        let mut app = showing(Screen::Help);
        press_escape(app.world_mut(), false);
        app.update();
        assert_eq!(*app.world().resource::<State<Screen>>(), Screen::Main);
    }
}
