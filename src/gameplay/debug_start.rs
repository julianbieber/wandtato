//! Lets a developer start a run where the thing to look at happens, by setting
//! environment variables. Release builds ignore them.

use std::{env, ffi::OsString, ops::RangeInclusive};

use bevy::prelude::*;

use super::{
    combat::{Health, Hit},
    matter::PlayerFeels,
    player::Player,
    waves::WAVES,
};

const WAVE: &str = "WANDTATO_WAVE";
const GOLD: &str = "WANDTATO_GOLD";
const IMMORTAL: &str = "WANDTATO_IMMORTAL";
const PLAYER_FEELS: &str = "WANDTATO_PLAYER_FEELS";
const MOST_GOLD: u32 = 1_000_000;

/// Reads the variables once, while the app is built. Panics with a message naming the
/// variable if one has a value that makes no sense.
pub struct DebugStartPlugin;

impl Plugin for DebugStartPlugin {
    fn build(&self, app: &mut App) {
        if cfg!(debug_assertions) {
            match DebugStart::read(|name| env::var_os(name)) {
                Ok(start) => apply(start, app),
                Err(message) => panic!("{message}"),
            }
        }
    }
}

/// Lets the surfaces that `WANDTATO_PLAYER_FEELS` names affect the player, and reads no other
/// variable. Panics with a message naming it if its value makes no sense.
pub fn let_player_feel(app: &mut App) {
    if cfg!(debug_assertions) {
        match player_feels(env::var_os(PLAYER_FEELS)) {
            Ok(feels) => app.insert_resource(feels),
            Err(message) => panic!("{message}"),
        };
    }
}

/// What every run starts with. The default is an ordinary run.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub struct DebugStart {
    pub wave: u32,
    pub gold: u32,
    immortal: bool,
    player_feels: PlayerFeels,
}

impl Default for DebugStart {
    fn default() -> Self {
        Self {
            wave: 1,
            gold: 0,
            immortal: false,
            player_feels: PlayerFeels::default(),
        }
    }
}

impl DebugStart {
    fn read(variable: impl Fn(&str) -> Option<OsString>) -> Result<Self, String> {
        let number = |name, allowed: RangeInclusive<u32>, unset| {
            let Some(value) = variable(name) else {
                return Ok(unset);
            };
            value
                .to_str()
                .and_then(|text| text.parse().ok())
                .filter(|number| allowed.contains(number))
                .ok_or_else(|| {
                    let (least, most) = allowed.into_inner();
                    format!("{name} must be a whole number from {least} to {most}, not {value:?}")
                })
        };
        let ordinary = Self::default();
        Ok(Self {
            wave: number(WAVE, 1..=WAVES, ordinary.wave)?,
            gold: number(GOLD, 0..=MOST_GOLD, ordinary.gold)?,
            immortal: number(IMMORTAL, 0..=1, 0)? == 1,
            player_feels: player_feels(variable(PLAYER_FEELS))?,
        })
    }
}

fn player_feels(value: Option<OsString>) -> Result<PlayerFeels, String> {
    let Some(value) = value else {
        return Ok(PlayerFeels::default());
    };
    value.to_str().and_then(surfaces).ok_or_else(|| {
        format!(
            "{PLAYER_FEELS} must be all, none, or some of water,ice,lightning,steam with commas \
             between them, not {value:?}"
        )
    })
}

fn surfaces(names: &str) -> Option<PlayerFeels> {
    let mut feels = PlayerFeels::default();
    let names = match names {
        "none" => return Some(feels),
        "all" => "water,ice,lightning,steam",
        names => names,
    };
    for name in names.split(',') {
        match name {
            "water" => feels.water = true,
            "ice" => feels.ice = true,
            "lightning" => feels.lightning = true,
            "steam" => feels.steam = true,
            _ => return None,
        }
    }
    Some(feels)
}

fn apply(start: DebugStart, app: &mut App) {
    app.insert_resource(start)
        .insert_resource(start.player_feels);
    if start.immortal {
        app.add_observer(give_back_health);
    }
}

fn give_back_health(hit: On<Hit>, mut players: Query<&mut Health, With<Player>>) {
    if let Ok(mut health) = players.get_mut(hit.entity) {
        health.current += hit.damage;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        gameplay::{
            Phase,
            combat::CombatPlugin,
            gold::{Gold, GoldPlugin},
            hud::HudPlugin,
            player::PlayerPlugin,
            testing::{playing, run_frames},
            waves::WavesPlugin,
        },
        screens::Screen,
    };

    fn read(variables: &[(&str, &str)]) -> Result<DebugStart, String> {
        DebugStart::read(|name| {
            variables
                .iter()
                .find(|(set, _)| *set == name)
                .map(|(_, value)| value.into())
        })
    }

    fn run(variables: &[(&str, &str)]) -> App {
        let start = read(variables).unwrap();
        let mut app = playing((
            CombatPlugin,
            HudPlugin,
            PlayerPlugin,
            GoldPlugin,
            WavesPlugin,
            move |app: &mut App| apply(start, app),
        ));
        run_frames(&mut app, 1);
        app
    }

    fn shows(app: &mut App, start: &str) -> bool {
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .any(|text| text.0.starts_with(start))
    }

    fn hit_player(app: &mut App, damage: f32) {
        let entity = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        app.world_mut().trigger(Hit { entity, damage });
        run_frames(app, 2);
    }

    #[test]
    fn without_variables_a_run_is_ordinary() {
        assert_eq!(read(&[]), Ok(DebugStart::default()));
        let mut app = run(&[]);
        assert!(shows(&mut app, "Wave 1/10"));
        assert!(shows(&mut app, "Gold 0"));
        hit_player(&mut app, 60.0);
        assert!(shows(&mut app, "Health 40/100"));
    }

    #[test]
    fn a_run_starts_at_the_asked_wave_with_the_asked_gold() {
        let mut app = run(&[(WAVE, "10"), (GOLD, "500")]);
        assert!(shows(&mut app, "Wave 10/10"));
        assert!(shows(&mut app, "Gold 500"));
    }

    #[test]
    fn a_restarted_run_starts_at_the_same_place_again() {
        let mut app = run(&[(WAVE, "4"), (GOLD, "50")]);
        app.insert_resource(Gold(7));
        app.world_mut()
            .resource_mut::<NextState<Screen>>()
            .set(Screen::Gameplay);
        run_frames(&mut app, 2);
        assert!(shows(&mut app, "Wave 4/10"));
        assert!(shows(&mut app, "Gold 50"));
    }

    #[test]
    fn hits_take_no_health_from_an_immortal_player() {
        let mut app = run(&[(IMMORTAL, "1")]);
        for _ in 0..5 {
            hit_player(&mut app, 60.0);
            assert!(shows(&mut app, "Health 100/100"));
        }
        assert_eq!(
            *app.world().resource::<State<Phase>>().get(),
            Phase::Fighting
        );
    }

    #[test]
    fn the_player_feels_the_surfaces_that_are_named() {
        let feels = |value| {
            let feels = read(&[(PLAYER_FEELS, value)]).unwrap().player_feels;
            [feels.water, feels.ice, feels.lightning, feels.steam]
        };
        assert_eq!(feels("none"), [false; 4]);
        assert_eq!(feels("all"), [true; 4]);
        assert_eq!(feels("water"), [true, false, false, false]);
        assert_eq!(feels("steam,ice"), [false, true, false, true]);
        assert_eq!(feels("lightning"), [false, false, true, false]);
        let app = run(&[(PLAYER_FEELS, "ice,water")]);
        assert_eq!(
            *app.world().resource::<PlayerFeels>(),
            read(&[(PLAYER_FEELS, "water,ice")]).unwrap().player_feels
        );
    }

    #[test]
    fn a_value_that_makes_no_sense_is_refused_with_the_name_of_its_variable() {
        for (name, values) in [
            (WAVE, ["", "0", "11", "-1", "ten"]),
            (GOLD, ["", "-5", "1.5", "lots", "4294967295"]),
            (IMMORTAL, ["", "2", "-1", "yes", "true"]),
            (PLAYER_FEELS, ["", "1", "fire", "water ice", "water,"]),
        ] {
            for value in values {
                let message = read(&[(name, value)]).unwrap_err();
                assert!(message.contains(name), "{message}");
                assert!(message.contains(&format!("{value:?}")), "{message}");
            }
        }
    }
}
