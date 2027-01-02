//! The gold that lies in the level, what killed enemies leave behind, and how much of it
//! the player holds.

use bevy::prelude::*;

use super::{
    Phase, Step,
    arena::Level,
    combat::{Killed, Radius, touching},
    debug_start::DebugStart,
    enemy::Enemy,
    hud::GoldReadout,
    player::{self, Player, Stats},
};
use crate::screens::Screen;

const RADIUS: f32 = 8.0;
const PIECE_VALUE: u32 = 1;
const KILLS_PER_PIECE_IN_A_PILE: u32 = 3;
const PILE_SPREAD: f32 = 9.0;
const GOLDEN_ANGLE: f32 = 2.399_963;
const BELOW_BODIES: f32 = -1.0;

pub struct GoldPlugin;

impl Plugin for GoldPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Gold>()
            .init_resource::<Kills>()
            .init_resource::<DebugStart>()
            .add_observer(drop_gold)
            .add_systems(OnEnter(Screen::Gameplay), fill_purse)
            .add_systems(Update, (pick_up.in_set(Step::Collide), update_gold_readout));
    }
}

/// How much gold the player holds. Kept for the whole run, and back to what
/// [`DebugStart`] says when a new run starts.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Gold(pub u32);

#[derive(Component)]
pub struct GoldPiece;

#[derive(Resource, Default)]
struct Kills(u32);

/// Triggered when the player picks gold up, with how much it was. Gold from a sale is
/// not picked up.
#[derive(Event)]
pub struct Collected(pub u32);

fn fill_purse(start: Res<DebugStart>, mut gold: ResMut<Gold>) {
    *gold = Gold(start.gold);
}

fn drop_gold(
    killed: On<Killed>,
    level: Res<Level>,
    enemies: Query<&Transform, With<Enemy>>,
    mut kills: ResMut<Kills>,
    mut commands: Commands,
) {
    if let Ok(enemy_at) = enemies.get(killed.entity) {
        kills.0 += 1;
        if kills.0.is_multiple_of(KILLS_PER_PIECE_IN_A_PILE) {
            return;
        }
        let within_reach = level.clamp(enemy_at.translation.truncate(), player::RADIUS);
        commands.spawn(gold_piece(within_reach));
    }
}

/// A complete piece to spawn at `position`, lasting until it is picked up or the fight
/// ends.
pub fn gold_piece(position: Vec2) -> impl Bundle {
    (
        DespawnOnExit(Phase::Fighting),
        GoldPiece,
        Radius(RADIUS),
        Sprite::from_color(Color::srgb(0.85, 0.55, 0.1), Vec2::splat(2.0 * RADIUS)),
        Transform::from_translation(position.extend(BELOW_BODIES)),
    )
}

/// How many pieces the piles of a wave of `enemies` hold together: as many as its
/// enemies do not leave behind.
pub fn pieces_in_piles(enemies: u32) -> u32 {
    enemies / KILLS_PER_PIECE_IN_A_PILE
}

/// So many complete pieces in a heap around `middle`, to spawn. They last as long as
/// any [`gold_piece`].
pub fn pile_of_gold(middle: Vec2, pieces: u32) -> impl Iterator<Item = impl Bundle> {
    (0..pieces).map(move |index| {
        let aside = Vec2::from_angle(index as f32 * GOLDEN_ANGLE);
        gold_piece(middle + aside * PILE_SPREAD * (index as f32).sqrt())
    })
}

fn pick_up(
    player: Single<(&Transform, &Stats), With<Player>>,
    pieces: Query<(Entity, &Transform, &Radius), With<GoldPiece>>,
    mut gold: ResMut<Gold>,
    mut commands: Commands,
) {
    let (player_at, stats) = *player;
    for (piece, piece_at, radius) in &pieces {
        if touching(piece_at, *radius, player_at, Radius(stats.reach)) {
            gold.0 += PIECE_VALUE;
            commands.trigger(Collected(PIECE_VALUE));
            commands.entity(piece).despawn();
        }
    }
}

fn update_gold_readout(gold: Res<Gold>, mut readout: Single<&mut Text, With<GoldReadout>>) {
    readout.set_if_neq(Text(format!("Gold {}", gold.0)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        combat::{CombatPlugin, Health, Hit},
        enemy::{EnemyPlugin, enemy},
        hud::HudPlugin,
        items::Item,
        obstacle::{self, Obstacle},
        player::PlayerPlugin,
        testing::{count, playing, run_frames},
    };

    const FAR: Vec2 = Vec2::new(300.0, 100.0);
    const STILL: Enemy = Enemy {
        speed: 0.0,
        damage: 0.0,
    };

    fn fight() -> App {
        playing((
            CombatPlugin,
            HudPlugin,
            PlayerPlugin,
            EnemyPlugin,
            GoldPlugin,
        ))
    }

    fn kill(app: &mut App, entity: Entity) {
        app.world_mut().trigger(Hit {
            entity,
            damage: f32::MAX,
        });
        app.world_mut().flush();
    }

    fn kill_enemy_at(app: &mut App, position: Vec2) {
        let entity = app.world_mut().spawn(enemy(STILL, 10.0, position)).id();
        kill(app, entity);
    }

    fn player(app: &mut App) -> Entity {
        app.world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap()
    }

    fn put_player_at(app: &mut App, position: Vec2) {
        let player = player(app);
        app.world_mut()
            .get_mut::<Transform>(player)
            .unwrap()
            .translation = position.extend(0.0);
    }

    fn held(app: &App) -> u32 {
        app.world().resource::<Gold>().0
    }

    fn readout(app: &mut App) -> String {
        app.world_mut()
            .query_filtered::<&Text, With<GoldReadout>>()
            .single(app.world())
            .unwrap()
            .0
            .clone()
    }

    fn enter<S: States + bevy::state::state::FreelyMutableState>(app: &mut App, state: S) {
        app.world_mut().resource_mut::<NextState<S>>().set(state);
    }

    #[test]
    fn a_killed_enemy_leaves_gold_where_it_died() {
        let mut app = fight();
        kill_enemy_at(&mut app, FAR);
        run_frames(&mut app, 3);
        let piece = app
            .world_mut()
            .query_filtered::<&Transform, With<GoldPiece>>()
            .single(app.world())
            .unwrap();
        assert_eq!(piece.translation.truncate(), FAR);
        assert_eq!(held(&app), 0);
    }

    #[test]
    fn an_enemy_removed_without_being_killed_drops_nothing() {
        let mut app = fight();
        let entity = app.world_mut().spawn(enemy(STILL, 10.0, FAR)).id();
        app.world_mut().despawn(entity);
        run_frames(&mut app, 1);
        assert_eq!(count::<GoldPiece>(&mut app), 0);
    }

    #[test]
    fn a_killed_player_drops_nothing() {
        let mut app = fight();
        let player = player(&mut app);
        kill(&mut app, player);
        assert_eq!(count::<GoldPiece>(&mut app), 0);
    }

    #[test]
    fn touching_a_piece_picks_it_up_once_and_raises_the_readout() {
        let mut app = fight();
        run_frames(&mut app, 1);
        assert_eq!(readout(&mut app), "Gold 0");
        kill_enemy_at(&mut app, FAR);
        kill_enemy_at(&mut app, -FAR);
        put_player_at(&mut app, FAR);
        run_frames(&mut app, 3);
        assert_eq!(held(&app), PIECE_VALUE);
        assert_eq!(count::<GoldPiece>(&mut app), 1);
        assert_eq!(readout(&mut app), format!("Gold {PIECE_VALUE}"));
    }

    #[test]
    fn gold_dropped_in_a_corner_is_within_reach() {
        let mut app = fight();
        let corner = Level::default().clamp(Vec2::splat(1e6), 0.0);
        kill_enemy_at(&mut app, corner);
        let player = player(&mut app);
        let radius = app.world().get::<Radius>(player).unwrap().0;
        put_player_at(&mut app, Level::default().clamp(corner, radius));
        run_frames(&mut app, 1);
        assert_eq!(held(&app), PIECE_VALUE);
    }

    #[test]
    fn a_magnet_picks_up_gold_from_30_further_away() {
        let edge = Stats::default().reach + RADIUS;
        for (distance, without, with) in
            [(edge - 1.0, 1, 1), (edge + 29.0, 0, 1), (edge + 31.0, 0, 0)]
        {
            for (magnet, expected) in [(false, without), (true, with)] {
                let mut app = fight();
                let player = player(&mut app);
                if magnet {
                    let (mut health, mut stats) = app
                        .world_mut()
                        .query::<(&mut Health, &mut Stats)>()
                        .get_mut(app.world_mut(), player)
                        .unwrap();
                    Item::Magnet.apply(&mut health, &mut stats);
                }
                kill_enemy_at(&mut app, Vec2::new(distance, 0.0));
                run_frames(&mut app, 1);
                assert_eq!(held(&app), expected, "magnet {magnet} at {distance}");
            }
        }
    }

    #[test]
    fn the_end_of_the_fight_removes_pieces_but_not_held_gold() {
        let mut app = fight();
        app.insert_resource(Gold(7));
        kill_enemy_at(&mut app, FAR);
        enter(&mut app, Phase::Lost);
        run_frames(&mut app, 1);
        assert_eq!(count::<GoldPiece>(&mut app), 0);
        enter(&mut app, Phase::Fighting);
        run_frames(&mut app, 1);
        assert_eq!(held(&app), 7);
    }

    #[test]
    fn a_restart_from_the_death_screen_starts_with_no_gold() {
        let mut app = fight();
        app.insert_resource(Gold(7));
        enter(&mut app, Phase::Lost);
        run_frames(&mut app, 1);
        enter(&mut app, Screen::Gameplay);
        enter(&mut app, Phase::Fighting);
        run_frames(&mut app, 1);
        assert_eq!(held(&app), 0);
        assert_eq!(readout(&mut app), "Gold 0");
    }

    #[test]
    fn leaving_the_run_removes_pieces_and_the_next_one_starts_with_no_gold() {
        let mut app = fight();
        app.insert_resource(Gold(7));
        kill_enemy_at(&mut app, FAR);
        enter(&mut app, Screen::Main);
        run_frames(&mut app, 1);
        assert_eq!(count::<GoldPiece>(&mut app), 0);
        enter(&mut app, Screen::Gameplay);
        run_frames(&mut app, 1);
        assert_eq!(held(&app), 0);
    }

    #[test]
    fn what_the_killed_leave_behind_and_the_piles_are_one_piece_for_every_enemy() {
        for enemies in [33, 38, 78] {
            let mut app = fight();
            for _ in 0..enemies {
                kill_enemy_at(&mut app, FAR);
            }
            let dropped = count::<GoldPiece>(&mut app) as u32;
            assert_eq!(dropped + pieces_in_piles(enemies), enemies);
        }
    }

    #[test]
    fn a_pile_holds_its_pieces_close_together() {
        let mut app = fight();
        for piece in pile_of_gold(FAR, 7) {
            app.world_mut().spawn(piece);
        }
        assert_eq!(count::<GoldPiece>(&mut app), 7);
        put_player_at(&mut app, FAR);
        run_frames(&mut app, 1);
        assert_eq!(held(&app), 7);
    }

    #[test]
    fn gold_dropped_inside_a_rock_lies_where_the_player_can_stand() {
        let mut app = fight();
        app.insert_resource(Level::with_obstacles(vec![Obstacle {
            kind: obstacle::Kind::Rock,
            at: FAR,
            radius: 40.0,
        }]));
        kill_enemy_at(&mut app, FAR + Vec2::new(3.0, 1.0));
        let piece = app
            .world_mut()
            .query_filtered::<&Transform, With<GoldPiece>>()
            .single(app.world())
            .unwrap()
            .translation
            .truncate();
        let level = app.world().resource::<Level>();
        assert!(level.has_room(piece, player::RADIUS), "{piece}");
    }

    #[test]
    fn gold_dropped_at_a_wall_lies_where_the_player_can_stand() {
        let mut app = fight();
        app.insert_resource(Level::with_a_wall_from_100_to_160_open_around_y_250());
        kill_enemy_at(&mut app, Vec2::new(110.0, 0.0));
        let piece = app
            .world_mut()
            .query_filtered::<&Transform, With<GoldPiece>>()
            .single(app.world())
            .unwrap()
            .translation
            .truncate();
        let level = app.world().resource::<Level>();
        assert!(level.has_room(piece, player::RADIUS), "{piece}");
    }
}
