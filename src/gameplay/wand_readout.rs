//! The strip below the arena that shows, for every wand the player holds, what it is
//! about to cast and what it is waiting for.

use bevy::{prelude::*, text::LineHeight};

use super::{
    Phase, Step,
    player::Player,
    sigil::{color, shade, sigil},
    spell::Spell,
    wand::Wand,
};
use crate::theme::BONE;

const SLOT_SIZE: f32 = 20.0;
const BAR_WIDTH: f32 = 90.0;
const BAR_HEIGHT: f32 = 6.0;
const LABEL_WIDTH: f32 = 50.0;
const LABEL_SIZE: f32 = 12.0;

const BACKDROP: Color = Color::srgba(0.055, 0.041, 0.039, 0.85);
const TROUGH: Color = Color::srgb(0.2, 0.15, 0.14);
const EMPTY_SLOT: Color = Color::srgb(0.13, 0.1, 0.095);
const NEXT: Color = BONE;
const MANA: Color = Color::srgb(0.36, 0.56, 0.86);
const RECHARGE: Color = Color::srgb(0.85, 0.42, 0.2);

/// Shows the wands while a wave is being fought. Spells are expected to stay in their
/// slots until it ends.
pub struct WandReadoutPlugin;

impl Plugin for WandReadoutPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Phase::Fighting), show_wands)
            .add_systems(Update, (mark_next_spell, fill_bars).after(Step::Fire));
    }
}

#[derive(Component)]
struct ShownSlot {
    wand: Entity,
    index: usize,
}

#[derive(Component)]
struct Bar {
    wand: Entity,
    share: Share,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Share {
    Mana,
    NeededMana,
    Recharge,
}

impl Share {
    fn of(self, wand: &Wand) -> f32 {
        match self {
            Self::Mana => wand.mana_share(),
            Self::NeededMana => wand.needed_mana_share(),
            Self::Recharge => wand.recharge_share(),
        }
    }
}

fn show_wands(
    held: Single<&Children, With<Player>>,
    wands: Query<(Entity, &Wand)>,
    mut commands: Commands,
) {
    commands
        .spawn((
            DespawnOnExit(Phase::Fighting),
            Node {
                position_type: PositionType::Absolute,
                bottom: px(4),
                width: percent(100),
                justify_content: JustifyContent::Center,
                column_gap: px(16),
                ..default()
            },
        ))
        .with_children(|strip| {
            for (entity, wand) in wands.iter_many(held.iter()).flatten() {
                strip
                    .spawn((
                        Node {
                            align_items: AlignItems::Center,
                            column_gap: px(10),
                            padding: UiRect::axes(px(6), px(2)),
                            ..default()
                        },
                        BackgroundColor(BACKDROP),
                    ))
                    .with_children(|row| {
                        show_slots(row, entity, wand);
                        row.spawn(bars(entity));
                    });
            }
        });
}

fn show_slots(row: &mut ChildSpawnerCommands, entity: Entity, wand: &Wand) {
    row.spawn(Node {
        column_gap: px(2),
        ..default()
    })
    .with_children(|slots| {
        for (index, spell) in wand.slots().iter().enumerate() {
            let mut slot = slots.spawn((
                ShownSlot {
                    wand: entity,
                    index,
                },
                Node {
                    width: px(SLOT_SIZE),
                    height: px(SLOT_SIZE),
                    border: px(2).all(),
                    ..default()
                },
                BorderColor::all(Color::NONE),
                BackgroundColor(spell.map_or(EMPTY_SLOT, |spell| shade(color(spell)))),
            ));
            if let Some(spell) = *spell {
                slot.with_child(symbol(spell));
            }
        }
    });
}

fn symbol(spell: Spell) -> impl Bundle {
    (
        sigil(spell),
        Node {
            width: percent(100),
            height: percent(100),
            ..default()
        },
    )
}

fn bars(wand: Entity) -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            ..default()
        },
        children![
            (
                labelled_row(),
                children![
                    label("Mana"),
                    (
                        trough(),
                        children![
                            fill(wand, Share::Mana, MANA),
                            (
                                Bar {
                                    wand,
                                    share: Share::NeededMana,
                                },
                                Node {
                                    border: px(2).right(),
                                    ..layer()
                                },
                                BorderColor::all(NEXT),
                            ),
                        ],
                    ),
                ],
            ),
            (
                labelled_row(),
                children![
                    label("Recharge"),
                    (trough(), children![fill(wand, Share::Recharge, RECHARGE)]),
                ],
            ),
        ],
    )
}

fn labelled_row() -> Node {
    Node {
        align_items: AlignItems::Center,
        ..default()
    }
}

fn label(text: &str) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(LABEL_SIZE),
            ..default()
        },
        LineHeight::RelativeToFont(1.0),
        TextColor(BONE),
        Node {
            width: px(LABEL_WIDTH),
            ..default()
        },
    )
}

fn trough() -> impl Bundle {
    (
        Node {
            width: px(BAR_WIDTH),
            height: px(BAR_HEIGHT),
            ..default()
        },
        BackgroundColor(TROUGH),
    )
}

fn fill(wand: Entity, share: Share, color: Color) -> impl Bundle {
    (Bar { wand, share }, layer(), BackgroundColor(color))
}

fn layer() -> Node {
    Node {
        position_type: PositionType::Absolute,
        width: percent(0),
        height: percent(100),
        ..default()
    }
}

fn mark_next_spell(wands: Query<&Wand>, mut slots: Query<(&ShownSlot, &mut BorderColor)>) {
    for (slot, mut border) in &mut slots {
        let next = wands.get(slot.wand).ok().and_then(Wand::next_spell);
        let color = if next == Some(slot.index) {
            NEXT
        } else {
            Color::NONE
        };
        border.set_if_neq(BorderColor::all(color));
    }
}

fn fill_bars(wands: Query<&Wand>, mut bars: Query<(&Bar, &mut Node)>) {
    for (bar, mut node) in &mut bars {
        if let Ok(wand) = wands.get(bar.wand) {
            let width = percent(100.0 * bar.share.of(wand));
            if node.width != width {
                node.width = width;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        enemy::{Enemy, enemy},
        player::PlayerPlugin,
        testing::{count, playing, run_frames},
        wand::{Design, WandPlugin},
    };

    fn fight() -> App {
        let mut app = playing((PlayerPlugin, WandPlugin, WandReadoutPlugin));
        run_frames(&mut app, 1);
        app
    }

    fn send_enemy(app: &mut App) {
        let still = Enemy {
            speed: 0.0,
            damage: 0.0,
        };
        app.world_mut()
            .spawn(enemy(still, 1000.0, Vec2::new(0.0, 200.0)));
    }

    fn enter(app: &mut App, phase: Phase) {
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(phase);
        run_frames(app, 1);
    }

    fn give_wand(app: &mut App, wand: Wand) -> Entity {
        let player = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        app.world_mut().spawn((wand, ChildOf(player))).id()
    }

    fn starting_wand(app: &mut App) -> Entity {
        app.world_mut()
            .query_filtered::<Entity, With<Wand>>()
            .single(app.world())
            .unwrap()
    }

    fn width(app: &mut App, wand: Entity, share: Share) -> f32 {
        let widths: Vec<Val> = app
            .world_mut()
            .query::<(&Bar, &Node)>()
            .iter(app.world())
            .filter(|(bar, _)| bar.wand == wand && bar.share == share)
            .map(|(_, node)| node.width)
            .collect();
        let [Val::Percent(width)] = widths[..] else {
            panic!("not one bar with a share: {widths:?}");
        };
        width
    }

    fn marked(app: &mut App, wand: Entity) -> Vec<usize> {
        app.world_mut()
            .query::<(&ShownSlot, &BorderColor)>()
            .iter(app.world())
            .filter(|(slot, border)| slot.wand == wand && **border == BorderColor::all(NEXT))
            .map(|(slot, _)| slot.index)
            .collect()
    }

    #[test]
    fn the_recharge_bar_accounts_for_the_pause_of_the_starting_wand() {
        let mut app = fight();
        let wand = starting_wand(&mut app);
        assert_eq!(width(&mut app, wand, Share::Recharge), 100.0);
        send_enemy(&mut app);
        run_frames(&mut app, 1);
        assert_eq!(width(&mut app, wand, Share::Recharge), 0.0);
        run_frames(&mut app, 4);
        assert!((width(&mut app, wand, Share::Recharge) - 50.0).abs() < 0.01);
        assert!(width(&mut app, wand, Share::Mana) > width(&mut app, wand, Share::NeededMana));
    }

    #[test]
    fn an_expensive_wand_waits_with_a_full_recharge_bar_and_too_little_mana() {
        let mut app = fight();
        enter(&mut app, Phase::Break);
        let mut bombs = Wand::empty(Design::QUICK);
        for slot in 0..bombs.slots().len() {
            bombs.put(slot, Some(Spell::Bomb));
        }
        let wand = give_wand(&mut app, bombs);
        enter(&mut app, Phase::Fighting);
        send_enemy(&mut app);
        let waited = (0..50).any(|_| {
            run_frames(&mut app, 1);
            width(&mut app, wand, Share::Recharge) == 100.0
                && width(&mut app, wand, Share::Mana) < width(&mut app, wand, Share::NeededMana)
        });
        assert!(waited);
    }

    #[test]
    fn the_mark_moves_to_the_spell_cast_next() {
        let mut app = fight();
        enter(&mut app, Phase::Break);
        let mut sparks = Wand::empty(Design::QUICK);
        sparks.put(1, Some(Spell::Spark));
        sparks.put(2, Some(Spell::Spark));
        let wand = give_wand(&mut app, sparks);
        enter(&mut app, Phase::Fighting);
        assert_eq!(marked(&mut app, wand), [1]);
        send_enemy(&mut app);
        run_frames(&mut app, 1);
        assert_eq!(marked(&mut app, wand), [2]);
        run_frames(&mut app, 1);
        assert_eq!(marked(&mut app, wand), [1]);
    }

    #[test]
    fn a_filled_slot_shows_the_symbol_of_its_spell_and_an_empty_one_nothing() {
        let mut app = fight();
        let wand = starting_wand(&mut app);
        let held = app.world().get::<Wand>(wand).unwrap().slots().to_vec();
        let mut slots = app.world_mut().query::<(&ShownSlot, Option<&Children>)>();
        for (slot, children) in slots.iter(app.world()) {
            let shown = children
                .and_then(|children| app.world().get::<ImageNode>(children[0]))
                .map(|image| image.rect);
            assert_eq!(shown, held[slot.index].map(|spell| sigil(spell).rect));
        }
    }

    #[test]
    fn every_wand_held_is_shown_with_all_its_slots_in_the_next_fight() {
        let mut app = fight();
        assert_eq!(count::<ShownSlot>(&mut app), 4);
        enter(&mut app, Phase::Break);
        assert_eq!(count::<ShownSlot>(&mut app), 0);
        give_wand(&mut app, Wand::empty(Design::QUICK));
        give_wand(&mut app, Wand::empty(Design::DEEP));
        enter(&mut app, Phase::Fighting);
        assert_eq!(count::<ShownSlot>(&mut app), 4 + 3 + 7);
        assert_eq!(count::<Bar>(&mut app), 3 * 3);
    }
}
