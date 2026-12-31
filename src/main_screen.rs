//! The screens outside gameplay: the main menu, and the help page with its glossary.

use bevy::{
    camera::ScalingMode,
    feathers::{
        controls::FeathersButton,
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
    tooltip::{RegisterTooltip, Tooltip, TooltipContent, render_content},
};

const NAME: &str = "Wandtato";
const CAN_QUIT: bool = cfg!(not(target_family = "wasm"));

const HELP: [(&str, &str); 6] = [
    (
        "The night",
        "You are alone in the dark with a lantern, and things come for its light. Some \
         want to touch you, some spit from afar. At zero health you die, and nothing you \
         gathered is kept. Survive ten waves to win.",
    ),
    (
        "You",
        "Move with W A S D or the arrow keys. That is all your hands have to do: your \
         [[wand|wands]] fire by themselves, at whatever is nearest to you.",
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
        "The dead drop gold. Walk over it before the wave ends, or it is lost. Between waves \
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
         explosion hurts every enemy around the hit.",
    ),
    (
        "modifier",
        "Modifier",
        "Changes the next [[projectile]] to its right. Damage up makes it hit harder, Bounce \
         makes it ricochet. With no projectile after it, it is wasted.",
    ),
    (
        "multicast",
        "Multicast",
        "Casts several spells at once. Double cast takes the next two to its right and \
         releases them together.",
    ),
    (
        "trigger",
        "Trigger",
        "A [[projectile]] that carries the next spell to its right and casts it where it hits \
         an enemy. Trigger spark before Bomb: the bomb goes off where the spark strikes.",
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
            display: Display::Flex,
            flex_direction: FlexDirection::Column,
            width: percent(100),
            height: percent(100),
            row_gap: px(10),
        }
        ThemeBackgroundColor(tokens::WINDOW_BG)
        Children[
            Text({NAME})
            TextFont { font_size: FontSize::Px(48.0) }
            Node { align_self: AlignSelf::Center }
            --
            @FeathersButton{
                @caption: bsn! {Text("Play!") ThemedText}
            }
            on(go_to_play)
            AutoFocus
            --
            @FeathersButton{
                @caption: bsn! {Text("Help") ThemedText}
            }
            on(go_to_help)
            Tooltip::Key("help")
            AutoFocus
            --
            {quit_button}
        ]
    }
}

fn quit_button() -> impl Scene {
    bsn! {
        @FeathersButton{
            @caption: bsn! {Text("Quit") ThemedText}
        }
        on(quit)
        AutoFocus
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
        TextFont::from_font_size(14.0),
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

    fn texts_of_a_menu(can_quit: bool) -> Vec<String> {
        let mut app = showing(Screen::Help);
        let menu = app
            .world_mut()
            .spawn_scene(main_root(can_quit))
            .unwrap()
            .id();
        let world = app.world();
        world
            .entity(menu)
            .get::<Children>()
            .unwrap()
            .iter()
            .flat_map(|child| {
                std::iter::once(child).chain(
                    world
                        .get::<Children>(child)
                        .into_iter()
                        .flat_map(|captions| captions.iter()),
                )
            })
            .filter_map(|entity| world.get::<Text>(entity))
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
