//! What the player achieved in a run, counted while it lasts and told when it is over.

use bevy::prelude::*;

use super::{
    combat::Killed,
    enemy::Enemy,
    gold::Collected,
    player::Player,
    wand::Wand,
    waves::{WAVES, Wave},
    workshop::{card_text, slot_frame, spell_tile, wand_label},
};
use crate::{
    screens::Screen,
    theme::{BONE, OLD_GOLD},
};

const TEXT_SIZE: f32 = 18.0;
const NAME_SIZE: f32 = 16.0;
const NAME_WIDTH: f32 = 104.0;

/// Counts from the start of a run, and fills every [`summary`] that is spawned.
pub struct TallyPlugin;

impl Plugin for TallyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Tally>()
            .add_observer(count_kill)
            .add_observer(count_gold)
            .add_observer(fill_summary)
            .add_systems(OnEnter(Screen::Gameplay), start_over);
    }
}

#[derive(Resource, Clone, Copy, PartialEq, Debug, Default)]
struct Tally {
    kills: u32,
    gold: u32,
}

#[derive(Component, Default, Clone)]
struct Summary;

/// The wave reached, the enemies killed, the gold collected and the wands held, as they
/// are when it is spawned. Needs a run, which may be over.
pub fn summary() -> impl Scene {
    bsn! {
        Summary
        Node { flex_direction: FlexDirection::Column, row_gap: px(8) }
    }
}

fn start_over(mut tally: ResMut<Tally>) {
    *tally = Tally::default();
}

fn count_kill(killed: On<Killed>, enemies: Query<(), With<Enemy>>, mut tally: ResMut<Tally>) {
    if enemies.contains(killed.entity) {
        tally.kills += 1;
    }
}

fn count_gold(collected: On<Collected>, mut tally: ResMut<Tally>) {
    tally.gold += collected.0;
}

fn fill_summary(
    summary: On<Add<Summary>>,
    wave: Res<Wave>,
    tally: Res<Tally>,
    held: Single<&Children, With<Player>>,
    wands: Query<&Wand>,
    mut commands: Commands,
) {
    let lines = [
        (format!("Wave reached: {} of {WAVES}", wave.number()), BONE),
        (format!("Enemies killed: {}", tally.kills), BONE),
        (format!("Gold collected: {}", tally.gold), OLD_GOLD),
    ];
    for (line, color) in lines {
        commands.spawn((card_text(line, TEXT_SIZE, color), ChildOf(summary.entity)));
    }
    for wand in wands.iter_many(*held).flatten() {
        spawn_wand(&mut commands, summary.entity, wand);
    }
}

fn spawn_wand(commands: &mut Commands, summary: Entity, wand: &Wand) {
    let row = commands
        .spawn((
            Node {
                column_gap: px(8),
                align_items: AlignItems::Center,
                ..default()
            },
            ChildOf(summary),
            children![wand_label(wand.design().name, NAME_SIZE, NAME_WIDTH)],
        ))
        .id();
    for spell in wand.slots() {
        let mut slot = commands.spawn((slot_frame(), ChildOf(row)));
        if let Some(spell) = spell {
            slot.with_child(spell_tile(*spell));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        Phase,
        combat::{CombatPlugin, Hit},
        enemy::enemy,
        gold::{Gold, GoldPlugin, gold_piece},
        player::PlayerPlugin,
        shop::sell_spell,
        spell::Spell,
        testing::{playing, run_frames},
        wand::{Design, WandPlugin},
        waves::WavesPlugin,
    };

    const FAR: Vec2 = Vec2::new(400.0, 200.0);

    fn run() -> App {
        playing((
            CombatPlugin,
            PlayerPlugin,
            GoldPlugin,
            WandPlugin,
            WavesPlugin,
            TallyPlugin,
        ))
    }

    fn enter(app: &mut App, phase: Phase) {
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(phase);
        app.update();
    }

    fn try_again(app: &mut App) {
        app.world_mut()
            .resource_mut::<NextState<Screen>>()
            .set(Screen::Gameplay);
        enter(app, Phase::Fighting);
    }

    fn player(app: &mut App) -> Entity {
        app.world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap()
    }

    fn kill_enemies(app: &mut App, number: u32) {
        let still = Enemy {
            speed: 0.0,
            damage: 0.0,
        };
        for _ in 0..number {
            let entity = app.world_mut().spawn(enemy(still, 10.0, FAR)).id();
            app.world_mut().trigger(Hit {
                entity,
                damage: 10.0,
            });
            app.world_mut().flush();
        }
    }

    fn tally(app: &App) -> Tally {
        *app.world().resource::<Tally>()
    }

    fn texts(app: &mut App, root: Entity) -> Vec<String> {
        let mut children = app.world_mut().query::<&Children>();
        let mut texts = app.world_mut().query::<&Text>();
        let children = children.query(app.world());
        let texts = texts.query(app.world());
        children
            .iter_descendants_depth_first(root)
            .filter_map(|entity| texts.get(entity).ok())
            .map(|text| text.0.clone())
            .collect()
    }

    fn summary_texts(app: &mut App) -> Vec<String> {
        let summary = app.world_mut().spawn(Summary).id();
        app.world_mut().flush();
        texts(app, summary)
    }

    #[test]
    fn only_killed_enemies_count_as_kills() {
        let mut app = run();
        kill_enemies(&mut app, 3);
        let player = player(&mut app);
        app.world_mut().trigger(Hit {
            entity: player,
            damage: f32::MAX,
        });
        app.world_mut().flush();
        assert_eq!(tally(&app).kills, 3);
    }

    #[test]
    fn gold_counts_when_it_is_picked_up_and_not_when_a_spell_is_sold_or_gold_is_spent() {
        let mut app = run();
        for _ in 0..2 {
            app.world_mut().spawn(gold_piece(Vec2::ZERO));
        }
        app.world_mut().spawn(gold_piece(FAR));
        run_frames(&mut app, 1);
        assert_eq!(tally(&app).gold, 2);
        sell_spell(Spell::Bomb, &mut app.world_mut().resource_mut::<Gold>());
        run_frames(&mut app, 1);
        app.insert_resource(Gold(0));
        run_frames(&mut app, 1);
        assert_eq!(tally(&app).gold, 2);
    }

    #[test]
    fn a_run_lost_in_its_second_wave_is_summed_up_over_both() {
        let mut app = run();
        kill_enemies(&mut app, 3);
        enter(&mut app, Phase::Break);
        let player = player(&mut app);
        app.world_mut()
            .query::<&mut Wand>()
            .single_mut(app.world_mut())
            .unwrap()
            .put(0, Some(Spell::Bomb));
        let mut quick = Wand::empty(Design::QUICK);
        quick.put(1, Some(Spell::Bounce));
        app.world_mut().spawn((quick, ChildOf(player)));
        enter(&mut app, Phase::Fighting);
        kill_enemies(&mut app, 2);
        enter(&mut app, Phase::Lost);
        assert_eq!(
            summary_texts(&mut app),
            [
                "Wave reached: 2 of 10",
                "Enemies killed: 5",
                "Gold collected: 0",
                "Starting wand",
                "Bomb",
                "Spark",
                "Spark",
                "Quick wand",
                "Bounce",
            ]
        );
    }

    #[test]
    fn trying_again_starts_from_nothing() {
        let mut app = run();
        kill_enemies(&mut app, 3);
        app.world_mut().spawn(gold_piece(Vec2::ZERO));
        run_frames(&mut app, 1);
        enter(&mut app, Phase::Break);
        enter(&mut app, Phase::Fighting);
        enter(&mut app, Phase::Lost);
        assert_ne!(tally(&app), Tally::default());
        try_again(&mut app);
        assert_eq!(tally(&app), Tally::default());
        assert_eq!(summary_texts(&mut app)[0], "Wave reached: 1 of 10");
    }
}
