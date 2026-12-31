//! Builds the app: the engine, UI and game plugins, and the theme they share. Started
//! with `autoplay` it prints how whole runs of the game went instead of opening it.

use std::{env, ops::RangeInclusive};

use bevy::{
    feathers::{FeathersPlugins, dark_theme::create_dark_theme, theme::UiTheme},
    prelude::*,
};

use crate::{
    escape::EscapePlugin,
    gameplay::autoplay::{play_all, table_head},
    screens::ScreenPlugin,
    tooltip::TooltipPlugin,
};

mod escape;
mod gameplay;
mod main_screen;
mod screens;
mod tooltip;

const SEEDS: RangeInclusive<u64> = 1..=10;

fn main() -> AppExit {
    let mut arguments = env::args().skip(1);
    if arguments.next().as_deref() == Some("autoplay") {
        return autoplay(arguments);
    }
    App::new()
        .add_plugins((
            DefaultPlugins,
            FeathersPlugins,
            EscapePlugin,
            TooltipPlugin,
            ScreenPlugin,
        ))
        .insert_resource(UiTheme(create_dark_theme()))
        .run()
}

fn autoplay(seeds: impl Iterator<Item = String>) -> AppExit {
    let Ok(mut seeds) = seeds
        .map(|seed| seed.parse())
        .collect::<Result<Vec<u64>, _>>()
    else {
        eprintln!("autoplay takes seeds, which are whole numbers from 0");
        return AppExit::error();
    };
    if seeds.is_empty() {
        seeds.extend(SEEDS);
    }
    println!("{}", table_head());
    for report in play_all(&seeds) {
        println!("{report}");
    }
    AppExit::Success
}
