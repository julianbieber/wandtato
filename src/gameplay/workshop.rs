//! The screen between two waves, where the player spends gold and arranges spells before
//! starting the next one.

use bevy::{
    feathers::theme::ThemedText,
    picking::events::{
        PointerClick, PointerDrag, PointerDragDrop, PointerDragEnd, PointerDragStart,
    },
    prelude::*,
    text::LineHeight,
    ui::InteractionDisabled,
    ui_widgets::Activate,
};

use super::{
    Phase,
    bag::Bag,
    combat::Health,
    gold::Gold,
    items::Item,
    menus::{TITLE_SIZE, leave, panel},
    player::{Player, Stats},
    shop::{Shop, WandOffer, resale_value, sell_spell},
    sigil::{color, shade, sigil},
    spell::Spell,
    wand::Wand,
};
use crate::{
    theme::{ASH, BONE, DRIED_BLOOD, HOLLOW, OLD_GOLD, button, heading},
    tooltip::{Tooltip, TooltipContent},
};

const SLOT_WIDTH: f32 = 78.0;
const SLOT_HEIGHT: f32 = 52.0;
const CARRIED: i32 = 1;
const ABOVE_CARRIED: i32 = CARRIED + 1;
const TILE_SYMBOL: f32 = 24.0;
const CARD_SYMBOL: f32 = 24.0;
const FADED: f32 = 0.35;
const WOOD: Color = Color::srgb(0.8, 0.6, 0.4);
const SELL_BACKGROUND: Color = Color::srgb(0.085, 0.062, 0.03);
const SELL_BORDER: Color = Color::srgb(0.42, 0.31, 0.13);
const SELL_BORDER_READY: Color = OLD_GOLD;

pub struct WorkshopPlugin;

impl Plugin for WorkshopPlugin {
    fn build(&self, app: &mut App) {
        add_rows(app);
        app.add_systems(OnEnter(Phase::Break), show_workshop);
    }
}

fn add_rows(app: &mut App) {
    app.add_observer(lay_out_bag)
        .add_observer(lay_out_shop)
        .add_systems(
            Update,
            (
                (lay_out_wands, fill_slots).chain(),
                fill_offers,
                update_stats_readout,
                update_reroll_button,
                update_sell_area,
            )
                .run_if(in_state(Phase::Break)),
        );
}

#[derive(Component, Default, Clone)]
struct WandList;

#[derive(Component)]
struct WandRow(Entity);

#[derive(Component, Default, Clone)]
struct BagRow;

#[derive(Component, Default, Clone)]
struct ShopRow;

#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Slot {
    Wand(Entity, usize),
    Bag(usize),
}

#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Offer {
    Spell(usize),
    Item,
    Wand,
}

#[derive(Component, Default, Clone)]
struct StatsReadout;

#[derive(Component, Default, Clone)]
struct RerollButton;

#[derive(Component, Default, Clone)]
struct RerollLabel;

struct Card {
    name: &'static str,
    description: String,
    price: u32,
    color: Color,
    affordable: bool,
    symbol: Option<ImageNode>,
    tooltip: Option<Tooltip>,
}

#[derive(Component)]
struct SpellTile(Spell);

#[derive(Component)]
struct Carried;

#[derive(Component)]
struct SellArea;

#[derive(Component)]
struct SellLabel;

fn show_workshop(mut commands: Commands) {
    commands.spawn_scene(bsn! {
        DespawnOnExit<Phase>(Phase::Break)
        @panel(70.0)
        Children [
            @heading("Wave survived", TITLE_SIZE)
            --
            @caption("")
            StatsReadout
            --
            @caption("Shop: click an offer to buy it, items work at once")
            --
            ShopRow
            Node { column_gap: px(8) }
            --
            @button(bsn_list! { Text("") RerollLabel ThemedText })
            RerollButton
            Node { align_self: AlignSelf::Start }
            on(reroll)
            --
            @caption("Wands, three at most: each casts from left to right, drag spells to move them")
            --
            WandList
            Node { flex_direction: FlexDirection::Column, row_gap: px(8) }
            --
            @caption("Bag: bought spells, not cast until dragged to a wand")
            --
            BagRow
            Node { column_gap: px(8) }
            --
            Node { column_gap: px(8) }
            Children [
                @button(bsn_list! { Text("Next wave") ThemedText })
                on(start_next_wave)
                --
                @button(bsn_list! { Text("Leave run") ThemedText })
                on(leave)
            ]
        ]
    });
}

fn start_next_wave(_: On<Activate>, mut next: ResMut<NextState<Phase>>) {
    next.set(Phase::Fighting);
}

fn reroll(_: On<Activate>, mut shop: ResMut<Shop>, mut gold: ResMut<Gold>) {
    shop.reroll(&mut gold);
}

fn caption(text: &'static str) -> impl Scene {
    bsn! {
        Text({text})
        TextFont { font_size: FontSize::Px(15.0) }
        LineHeight::RelativeToFont(1.1)
        TextColor({BONE})
    }
}

fn lay_out_wands(
    list: Single<Entity, With<WandList>>,
    rows: Query<&WandRow>,
    held: Single<&Children, With<Player>>,
    wands: Query<&Wand>,
    mut commands: Commands,
) {
    for entity in held.iter() {
        let Ok(wand) = wands.get(entity) else {
            continue;
        };
        if rows.iter().any(|row| row.0 == entity) {
            continue;
        }
        let row = commands
            .spawn((
                WandRow(entity),
                Node {
                    column_gap: px(8),
                    align_items: AlignItems::Center,
                    ..default()
                },
                ChildOf(*list),
                children![
                    wand_label(wand.design().name, 16.0, 104.0),
                    wand_label(wand.design().figures(), 13.0, 104.0),
                ],
            ))
            .id();
        for index in 0..wand.slots().len() {
            spawn_slot(&mut commands, row, Slot::Wand(entity, index));
        }
    }
}

pub fn wand_label(text: impl Into<String>, size: f32, width: f32) -> impl Bundle {
    (
        written(text, size, BONE),
        LineHeight::RelativeToFont(1.0),
        Node {
            width: px(width),
            flex_shrink: 0.0,
            ..default()
        },
    )
}

fn lay_out_bag(row: On<Add<BagRow>>, bag: Res<Bag>, mut commands: Commands) {
    for index in 0..bag.places().len() {
        spawn_slot(&mut commands, row.entity, Slot::Bag(index));
    }
    spawn_sell_area(&mut commands, row.entity);
}

fn spawn_sell_area(commands: &mut Commands, row: Entity) {
    commands
        .spawn((
            SellArea,
            Node {
                flex_grow: 1.0,
                height: px(SLOT_HEIGHT),
                border: px(2).all(),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BorderColor::all(SELL_BORDER),
            BackgroundColor(SELL_BACKGROUND),
            ChildOf(row),
            children![(
                SellLabel,
                card_text("", 16.0, BONE),
                Node {
                    padding: px(4).all(),
                    ..default()
                },
                BackgroundColor(SELL_BACKGROUND),
                GlobalZIndex(ABOVE_CARRIED),
            )],
        ))
        .observe(drop_for_sale);
}

fn spawn_slot(commands: &mut Commands, row: Entity, slot: Slot) {
    commands
        .spawn((slot, slot_frame(), ChildOf(row)))
        .observe(drop_spell);
}

/// An empty slot, to be filled with a [`spell_tile`].
pub fn slot_frame() -> impl Bundle {
    (
        Node {
            width: px(SLOT_WIDTH),
            height: px(SLOT_HEIGHT),
            border: px(2).all(),
            padding: px(1).all(),
            ..default()
        },
        BorderColor::all(DRIED_BLOOD),
        BackgroundColor(HOLLOW),
    )
}

fn lay_out_shop(row: On<Add<ShopRow>>, shop: Res<Shop>, mut commands: Commands) {
    let spells = (0..shop.spells().len()).map(Offer::Spell);
    for offer in spells.chain([Offer::Item, Offer::Wand]) {
        commands
            .spawn((
                offer,
                Node {
                    flex_basis: px(0),
                    flex_grow: 1.0,
                    height: px(120),
                    padding: px(6).all(),
                    border: px(2).all(),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(3),
                    ..default()
                },
                ChildOf(row.entity),
            ))
            .observe(buy_offer);
    }
}

fn fill_slots(
    wands: Query<Ref<Wand>>,
    bag: Res<Bag>,
    slots: Query<(Entity, Ref<Slot>)>,
    mut commands: Commands,
) {
    for (entity, slot) in &slots {
        let (changed, spell) = match *slot {
            Slot::Wand(wand, index) => {
                let Ok(wand) = wands.get(wand) else {
                    continue;
                };
                (wand.is_changed(), wand.slots()[index])
            }
            Slot::Bag(index) => (bag.is_changed(), bag.places()[index]),
        };
        if !changed && !slot.is_added() {
            continue;
        }
        commands.entity(entity).despawn_children();
        if let Some(spell) = spell {
            commands
                .spawn((spell_tile(spell), ChildOf(entity)))
                .observe(lift_spell)
                .observe(carry_spell)
                .observe(let_go_of_spell);
        }
    }
}

fn fill_offers(
    shop: Res<Shop>,
    gold: Res<Gold>,
    bag: Res<Bag>,
    wands: Query<&Wand>,
    offers: Query<(Entity, Ref<Offer>)>,
    mut commands: Commands,
) {
    for (entity, offer) in &offers {
        if !shop.is_changed() && !gold.is_changed() && !bag.is_changed() && !offer.is_added() {
            continue;
        }
        let card = match *offer {
            Offer::Spell(place) => shop.spells()[place]
                .map(|spell| spell_card(spell, shop.can_buy_spell(place, *gold, &bag))),
            Offer::Item => shop
                .item()
                .map(|item| item_card(item, shop.can_buy_item(*gold))),
            Offer::Wand => shop
                .wand()
                .map(|wand| wand_card(wand, shop.can_buy_wand(*gold, wands.iter().len()))),
        };
        let mut place = commands.entity(entity);
        place.despawn_children();
        let Some(card) = card else {
            place.insert((
                BackgroundColor(HOLLOW),
                BorderColor::all(HOLLOW),
                children![card_text("Sold", 16.0, ASH)],
            ));
            continue;
        };
        let inks = if card.affordable {
            [card.color, BONE, OLD_GOLD]
        } else {
            [ASH; 3]
        };
        let (background, edge) = if card.affordable {
            (shade(card.color), card.color.mix(&HOLLOW, 0.4))
        } else {
            (HOLLOW, card.color.mix(&HOLLOW, 0.8))
        };
        place.insert((
            BackgroundColor(background),
            BorderColor::all(edge),
            children![
                card_text(card.name, 18.0, inks[0]),
                card_text(card.description, 14.0, inks[1]),
                card_text(format!("{} gold", card.price), 16.0, inks[2]),
            ],
        ));
        if let Some(mut symbol) = card.symbol {
            if !card.affordable {
                symbol.color.set_alpha(FADED);
            }
            place.with_child((
                symbol,
                Node {
                    position_type: PositionType::Absolute,
                    right: px(4),
                    top: px(4),
                    ..square(CARD_SYMBOL)
                },
                Pickable::IGNORE,
            ));
        }
        if let Some(tooltip) = card.tooltip {
            place.with_child((
                tooltip,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    top: px(0),
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
            ));
        }
    }
}

fn spell_card(spell: Spell, affordable: bool) -> Card {
    Card {
        name: spell.name(),
        description: spell.description().to_owned(),
        price: spell.price(),
        color: color(spell),
        affordable,
        symbol: Some(sigil(spell)),
        tooltip: Some(spell_tooltip(spell)),
    }
}

fn item_card(item: Item, affordable: bool) -> Card {
    Card {
        name: item.name(),
        description: item.description().to_owned(),
        price: item.price(),
        color: BONE,
        affordable,
        symbol: None,
        tooltip: None,
    }
}

fn wand_card(wand: WandOffer, affordable: bool) -> Card {
    Card {
        name: wand.design.name,
        description: wand.design.figures(),
        price: wand.price,
        color: WOOD,
        affordable,
        symbol: None,
        tooltip: None,
    }
}

fn update_stats_readout(
    player: Single<(&Health, &Stats), With<Player>>,
    mut readout: Single<&mut Text, With<StatsReadout>>,
) {
    let (health, stats) = *player;
    readout.set_if_neq(Text(format!(
        "You: maximum health {:.0}, speed {:.0}, pick-up reach {:.0}",
        health.max, stats.speed, stats.reach
    )));
}

fn update_reroll_button(
    shop: Res<Shop>,
    gold: Res<Gold>,
    button: Single<(Entity, Has<InteractionDisabled>), With<RerollButton>>,
    mut label: Single<&mut Text, With<RerollLabel>>,
    mut commands: Commands,
) {
    label.set_if_neq(Text(format!("Reroll ({} gold)", shop.reroll_price())));
    let (button, disabled) = *button;
    match (shop.can_reroll(*gold), disabled) {
        (true, true) => {
            commands.entity(button).remove::<InteractionDisabled>();
        }
        (false, false) => {
            commands.entity(button).insert(InteractionDisabled);
        }
        _ => {}
    }
}

fn update_sell_area(
    carried: Query<&SpellTile, With<Carried>>,
    mut label: Single<&mut Text, With<SellLabel>>,
    mut border: Single<&mut BorderColor, With<SellArea>>,
) {
    let (text, color) = match carried.iter().next() {
        Some(&SpellTile(spell)) => (
            format!("Sell {} for {} gold", spell.name(), resale_value(spell)),
            SELL_BORDER_READY,
        ),
        None => (
            "Sell a spell here for half its price".to_owned(),
            SELL_BORDER,
        ),
    };
    label.set_if_neq(Text(text));
    border.set_if_neq(BorderColor::all(color));
}

pub fn card_text(text: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (written(text, size, color), LineHeight::RelativeToFont(1.1))
}

fn written(text: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
        Pickable::IGNORE,
    )
}

/// A spell as it lies in a slot, filling it, with a tooltip.
pub fn spell_tile(spell: Spell) -> impl Bundle {
    (
        SpellTile(spell),
        spell_tooltip(spell),
        Node {
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(shade(color(spell))),
        children![
            (sigil(spell), square(TILE_SYMBOL), Pickable::IGNORE),
            card_text(spell.name(), 14.0, BONE),
        ],
    )
}

fn square(side: f32) -> Node {
    Node {
        width: px(side),
        height: px(side),
        ..default()
    }
}

fn spell_tooltip(spell: Spell) -> Tooltip {
    let mut lines = vec![spell.kind().to_owned(), spell.description().to_owned()];
    lines.extend(spell.damage().map(|damage| format!("Damage {damage}")));
    lines.push(format!("Mana cost {}", spell.mana_cost()));
    Tooltip::Inline(TooltipContent::new(&lines.join("\n")).with_title(spell.name()))
}

fn lift_spell(start: On<PointerDragStart>, mut commands: Commands) {
    commands
        .entity(start.entity)
        .insert((Carried, Pickable::IGNORE, GlobalZIndex(CARRIED)));
}

fn carry_spell(drag: On<PointerDrag>, ui_scale: Res<UiScale>, mut tiles: Query<&mut UiTransform>) {
    if let Ok(mut transform) = tiles.get_mut(drag.entity) {
        let distance = drag.distance / ui_scale.0;
        transform.translation = Val2::px(distance.x, distance.y);
    }
}

fn let_go_of_spell(end: On<PointerDragEnd>, mut commands: Commands) {
    if let Ok(mut tile) = commands.get_entity(end.entity) {
        tile.try_remove::<(Carried, Pickable, GlobalZIndex)>()
            .try_insert(UiTransform::default());
    }
}

fn drop_spell(
    drop: On<PointerDragDrop>,
    slots: Query<&Slot>,
    tiles: Query<&ChildOf, With<SpellTile>>,
    mut wands: Query<&mut Wand>,
    mut bag: ResMut<Bag>,
) {
    let from = tiles
        .get(drop.dropped)
        .and_then(|tile| slots.get(tile.parent()));
    if let (Ok(&from), Ok(&to)) = (from, slots.get(drop.entity)) {
        let moved = put(from, None, &mut wands, &mut bag);
        let displaced = put(to, moved, &mut wands, &mut bag);
        if from != to {
            put(from, displaced, &mut wands, &mut bag);
        }
    }
}

fn drop_for_sale(
    drop: On<PointerDragDrop>,
    slots: Query<&Slot>,
    tiles: Query<&ChildOf, With<SpellTile>>,
    mut wands: Query<&mut Wand>,
    mut bag: ResMut<Bag>,
    mut gold: ResMut<Gold>,
) {
    let from = tiles
        .get(drop.dropped)
        .and_then(|tile| slots.get(tile.parent()));
    if let Ok(&from) = from
        && let Some(spell) = put(from, None, &mut wands, &mut bag)
    {
        sell_spell(spell, &mut gold);
    }
}

fn put(
    slot: Slot,
    spell: Option<Spell>,
    wands: &mut Query<&mut Wand>,
    bag: &mut ResMut<Bag>,
) -> Option<Spell> {
    match slot {
        Slot::Wand(wand, index) => wands
            .get_mut(wand)
            .ok()
            .and_then(|mut wand| wand.put(index, spell)),
        Slot::Bag(index) => bag.put(index, spell),
    }
}

fn buy_offer(
    click: On<PointerClick>,
    offers: Query<&Offer>,
    mut shop: ResMut<Shop>,
    mut gold: ResMut<Gold>,
    mut bag: ResMut<Bag>,
    wands: Query<&Wand>,
    player: Single<(Entity, &mut Health, &mut Stats), With<Player>>,
    mut commands: Commands,
) {
    let (player, mut health, mut stats) = player.into_inner();
    match offers.get(click.entity) {
        Ok(&Offer::Spell(place)) => shop.buy_spell(place, &mut gold, &mut bag),
        Ok(Offer::Item) => shop.buy_item(&mut gold, &mut health, &mut stats),
        Ok(Offer::Wand) => {
            if let Some(design) = shop.buy_wand(&mut gold, wands.iter().len()) {
                commands.spawn((Wand::empty(design), ChildOf(player)));
            }
        }
        Err(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use bevy::{
        camera::NormalizedRenderTarget,
        picking::{
            backend::HitData,
            events::{DragEntry, Pointer, PointerState},
            hover::Hovered,
            pointer::{Location, PointerButton, PointerId},
        },
    };

    use super::*;
    use crate::{
        gameplay::{
            bag::BagPlugin,
            gold::GoldPlugin,
            hud::HudPlugin,
            player::PlayerPlugin,
            shop::ShopPlugin,
            testing::{playing, run_frames},
            wand::{Design, WandPlugin},
            waves::WavesPlugin,
        },
        screens::Screen,
        tooltip::{TooltipPlugin, view::TooltipLayer},
    };

    fn at_the_workshop() -> App {
        let mut app = playing((
            HudPlugin,
            WavesPlugin,
            PlayerPlugin,
            WandPlugin,
            BagPlugin,
            GoldPlugin,
            ShopPlugin,
            TooltipPlugin,
            add_rows,
        ));
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(Phase::Break);
        app.world_mut().spawn(WandList);
        app.world_mut().spawn(BagRow);
        app.world_mut().spawn(ShopRow);
        app.world_mut().spawn((StatsReadout, Text::default()));
        app.world_mut().spawn(RerollButton).observe(reroll);
        app.world_mut().spawn((RerollLabel, Text::default()));
        run_frames(&mut app, 2);
        app
    }

    fn entity_of(app: &mut App, wanted: Slot) -> Entity {
        app.world_mut()
            .query::<(Entity, &Slot)>()
            .iter(app.world())
            .find(|(_, slot)| **slot == wanted)
            .unwrap()
            .0
    }

    fn wand(app: &mut App, place: usize) -> Entity {
        let held = app
            .world_mut()
            .query_filtered::<&Children, With<Player>>()
            .single(app.world())
            .unwrap();
        held.iter()
            .filter(|child| app.world().get::<Wand>(*child).is_some())
            .nth(place)
            .unwrap()
    }

    fn held(app: &mut App) -> usize {
        app.world_mut().query::<&Wand>().iter(app.world()).len()
    }

    fn rows_shown(app: &mut App) -> Vec<Vec<String>> {
        let list = app
            .world_mut()
            .query_filtered::<&Children, With<WandList>>()
            .single(app.world())
            .unwrap();
        list.iter()
            .map(|row| {
                let parts = app.world().get::<Children>(row).unwrap().iter();
                parts
                    .filter_map(|part| app.world().get::<Text>(part))
                    .map(|text| text.0.clone())
                    .collect()
            })
            .collect()
    }

    fn shown(app: &mut App) -> Vec<Option<String>> {
        let count = wand_slots(app).len();
        let wand = wand(app, 0);
        (0..count)
            .map(|index| {
                let slot = entity_of(app, Slot::Wand(wand, index));
                let tile = *app.world().get::<Children>(slot)?.first()?;
                let parts = app.world().get::<Children>(tile)?.iter();
                let mut texts = parts.filter_map(|part| app.world().get::<Text>(part));
                texts.next().map(|text| text.0.clone())
            })
            .collect()
    }

    fn wand_slots(app: &mut App) -> Vec<Option<Spell>> {
        let wand = wand(app, 0);
        app.world().get::<Wand>(wand).unwrap().slots().to_vec()
    }

    fn mouse() -> Pointer {
        Pointer::new(
            PointerId::Mouse,
            Location {
                target: NormalizedRenderTarget::None {
                    width: 1,
                    height: 1,
                },
                position: Vec2::ZERO,
            },
        )
    }

    fn drag(app: &mut App, from: Slot, to: Slot) {
        let to = entity_of(app, to);
        drag_onto(app, from, to);
    }

    fn sell(app: &mut App, from: Slot) {
        let area = app
            .world_mut()
            .query_filtered::<Entity, With<SellArea>>()
            .single(app.world())
            .unwrap();
        drag_onto(app, from, area);
    }

    fn sell_label(app: &mut App) -> String {
        app.world_mut()
            .query_filtered::<&Text, With<SellLabel>>()
            .single(app.world())
            .unwrap()
            .0
            .clone()
    }

    fn drag_onto(app: &mut App, from: Slot, entity: Entity) {
        let from = entity_of(app, from);
        let dropped = app.world().get::<Children>(from).unwrap()[0];
        app.world_mut().trigger(PointerDragDrop {
            entity,
            pointer: mouse(),
            button: PointerButton::Primary,
            dropped,
            hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
        });
        run_frames(app, 1);
    }

    fn card_of(app: &mut App, wanted: Offer) -> Entity {
        app.world_mut()
            .query::<(Entity, &Offer)>()
            .iter(app.world())
            .find(|(_, offer)| **offer == wanted)
            .unwrap()
            .0
    }

    fn click(app: &mut App, offer: Offer) {
        let entity = card_of(app, offer);
        app.world_mut().trigger(PointerClick {
            entity,
            pointer: mouse(),
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
            duration: std::time::Duration::ZERO,
            count: 1,
        });
        run_frames(app, 1);
    }

    fn card_shown(app: &mut App, offer: Offer) -> (Vec<String>, Color) {
        let card = card_of(app, offer);
        let lines = app.world().get::<Children>(card).unwrap().iter();
        (
            lines
                .filter_map(|line| app.world().get::<Text>(line))
                .map(|text| text.0.clone())
                .collect(),
            app.world().get::<BackgroundColor>(card).unwrap().0,
        )
    }

    fn press_reroll(app: &mut App) {
        let button = app
            .world_mut()
            .query_filtered::<Entity, With<RerollButton>>()
            .single(app.world())
            .unwrap();
        app.world_mut().trigger(Activate { entity: button });
        run_frames(app, 1);
    }

    fn reroll_shown(app: &mut App) -> (String, bool) {
        let label = app
            .world_mut()
            .query_filtered::<&Text, With<RerollLabel>>()
            .single(app.world())
            .unwrap()
            .0
            .clone();
        let disabled = app
            .world_mut()
            .query_filtered::<Has<InteractionDisabled>, With<RerollButton>>()
            .single(app.world())
            .unwrap();
        (label, disabled)
    }

    fn stats_shown(app: &mut App) -> String {
        app.world_mut()
            .query_filtered::<&Text, With<StatsReadout>>()
            .single(app.world())
            .unwrap()
            .0
            .clone()
    }

    fn health_readout(app: &mut App) -> String {
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .find(|text| text.0.starts_with("Health"))
            .unwrap()
            .0
            .clone()
    }

    #[test]
    fn the_slots_show_what_the_wand_holds() {
        let mut app = at_the_workshop();
        let expected: Vec<Option<String>> = wand_slots(&mut app)
            .iter()
            .map(|spell| spell.map(|spell| spell.name().to_owned()))
            .collect();
        assert_eq!(shown(&mut app), expected);
    }

    fn symbols_in(app: &mut App, place: Entity) -> Vec<Option<Rect>> {
        let mut children = app.world_mut().query::<&Children>();
        children
            .query(app.world())
            .iter_descendants(place)
            .filter_map(|part| app.world().get::<ImageNode>(part))
            .map(|image| image.rect)
            .collect()
    }

    #[test]
    fn a_spell_wears_its_symbol_in_the_shop_the_bag_and_the_wand() {
        let mut app = at_the_workshop();
        app.world_mut()
            .resource_mut::<Bag>()
            .put(0, Some(Spell::Bomb));
        run_frames(&mut app, 1);
        let in_bag = entity_of(&mut app, Slot::Bag(0));
        assert_eq!(symbols_in(&mut app, in_bag), [sigil(Spell::Bomb).rect]);

        let wand = wand(&mut app, 0);
        let in_wand = entity_of(&mut app, Slot::Wand(wand, 0));
        assert_eq!(
            symbols_in(&mut app, in_wand),
            [sigil(Spell::DoubleCast).rect]
        );

        for gold in [0, 1000] {
            app.insert_resource(Gold(gold));
            run_frames(&mut app, 1);
            let offered = app.world().resource::<Shop>().spells()[1].unwrap();
            let card = card_of(&mut app, Offer::Spell(1));
            assert_eq!(symbols_in(&mut app, card), [sigil(offered).rect]);
        }
        click(&mut app, Offer::Spell(1));
        let card = card_of(&mut app, Offer::Spell(1));
        assert_eq!(symbols_in(&mut app, card), []);
    }

    #[test]
    fn dropping_a_spell_on_an_empty_slot_moves_it() {
        let mut app = at_the_workshop();
        let wand = wand(&mut app, 0);
        drag(&mut app, Slot::Wand(wand, 0), Slot::Wand(wand, 3));
        assert_eq!(
            wand_slots(&mut app),
            [
                None,
                Some(Spell::Spark),
                Some(Spell::Spark),
                Some(Spell::DoubleCast)
            ]
        );
        assert_eq!(shown(&mut app)[0], None);
        assert_eq!(shown(&mut app)[3].as_deref(), Some("Double cast"));
    }

    #[test]
    fn dropping_a_spell_on_another_swaps_them() {
        let mut app = at_the_workshop();
        let wand = wand(&mut app, 0);
        drag(&mut app, Slot::Wand(wand, 0), Slot::Wand(wand, 1));
        assert_eq!(
            wand_slots(&mut app)[..2],
            [Some(Spell::Spark), Some(Spell::DoubleCast)]
        );
    }

    #[test]
    fn dropping_a_spell_back_on_its_own_slot_keeps_it() {
        let mut app = at_the_workshop();
        let wand = wand(&mut app, 0);
        let before = wand_slots(&mut app);
        drag(&mut app, Slot::Wand(wand, 0), Slot::Wand(wand, 0));
        assert_eq!(wand_slots(&mut app), before);
    }

    #[test]
    fn selling_a_bomb_from_a_full_bag_pays_six_gold_and_lets_the_next_spell_be_bought() {
        let mut app = at_the_workshop();
        for place in 0..6 {
            app.world_mut()
                .resource_mut::<Bag>()
                .put(place, Some(Spell::Bomb));
        }
        app.insert_resource(Gold(10));
        run_frames(&mut app, 1);
        click(&mut app, Offer::Spell(0));
        assert_eq!(*app.world().resource::<Gold>(), Gold(10));

        sell(&mut app, Slot::Bag(4));
        assert_eq!(*app.world().resource::<Gold>(), Gold(16));
        assert_eq!(app.world().resource::<Bag>().free_place(), Some(4));

        let offered = app.world().resource::<Shop>().spells()[0];
        click(&mut app, Offer::Spell(0));
        assert_eq!(app.world().resource::<Bag>().places()[4], offered);
    }

    #[test]
    fn every_spell_of_a_wand_can_be_sold_the_last_one_included() {
        let mut app = at_the_workshop();
        let wand = wand(&mut app, 0);
        let mut worth = 0;
        for (index, spell) in wand_slots(&mut app).into_iter().enumerate() {
            if let Some(spell) = spell {
                sell(&mut app, Slot::Wand(wand, index));
                worth += spell.price() / 2;
            }
        }
        assert!(wand_slots(&mut app).iter().all(Option::is_none));
        assert!(shown(&mut app).iter().all(Option::is_none));
        assert_eq!(*app.world().resource::<Gold>(), Gold(worth));
    }

    #[test]
    fn the_sell_area_names_the_price_of_a_spell_only_while_it_is_dragged() {
        let mut app = at_the_workshop();
        app.world_mut()
            .resource_mut::<Bag>()
            .put(0, Some(Spell::Bomb));
        run_frames(&mut app, 1);
        let idle = sell_label(&mut app);
        assert_eq!(idle, "Sell a spell here for half its price");

        let slot = entity_of(&mut app, Slot::Bag(0));
        let entity = app.world().get::<Children>(slot).unwrap()[0];
        app.world_mut().trigger(PointerDragStart {
            entity,
            pointer: mouse(),
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
        });
        run_frames(&mut app, 1);
        assert_eq!(sell_label(&mut app), "Sell Bomb for 6 gold");

        app.world_mut().trigger(PointerDragEnd {
            entity,
            pointer: mouse(),
            button: PointerButton::Primary,
            distance: Vec2::ZERO,
        });
        run_frames(&mut app, 1);
        assert_eq!(sell_label(&mut app), idle);
        let bag = app.world().resource::<Bag>();
        assert_eq!(bag.places()[0], Some(Spell::Bomb));
        assert_eq!(*app.world().resource::<Gold>(), Gold(0));
    }

    #[test]
    fn a_clicked_offer_is_bought_and_can_be_dragged_into_the_wand() {
        let mut app = at_the_workshop();
        let wand = wand(&mut app, 0);
        app.insert_resource(Gold(1000));
        let offered = app.world().resource::<Shop>().spells()[1];
        click(&mut app, Offer::Spell(1));
        assert_eq!(app.world().resource::<Bag>().places()[0], offered);
        assert!(app.world().resource::<Gold>().0 < 1000);

        drag(&mut app, Slot::Bag(0), Slot::Wand(wand, 3));
        assert_eq!(wand_slots(&mut app)[3], offered);
        assert_eq!(app.world().resource::<Bag>().places()[0], None);
    }

    #[test]
    fn a_bought_wand_joins_empty_in_a_row_of_its_own_and_takes_spells_from_the_others() {
        let mut app = at_the_workshop();
        app.insert_resource(Shop::selling_wand(Design::QUICK, 25));
        app.insert_resource(Gold(26));
        click(&mut app, Offer::Wand);
        assert_eq!(*app.world().resource::<Gold>(), Gold(1));
        assert_eq!(card_shown(&mut app, Offer::Wand).0, ["Sold"]);
        let rows = rows_shown(&mut app);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1], ["Quick wand", &Design::QUICK.figures()]);

        let [first, second] = [0, 1].map(|place| wand(&mut app, place));
        let slots = |app: &App| app.world().get::<Wand>(second).unwrap().slots().to_vec();
        assert_eq!(slots(&app), [None, None, None]);
        drag(&mut app, Slot::Wand(first, 1), Slot::Wand(second, 0));
        assert_eq!(slots(&app), [Some(Spell::Spark), None, None]);
        assert_eq!(wand_slots(&mut app)[1], None);

        drag(&mut app, Slot::Wand(second, 0), Slot::Bag(2));
        assert_eq!(slots(&app), [None, None, None]);
        let bag = app.world().resource::<Bag>();
        assert_eq!(bag.places()[2], Some(Spell::Spark));
    }

    #[test]
    fn the_wand_card_shows_its_offer_and_greys_out_once_three_wands_are_held() {
        let mut app = at_the_workshop();
        app.insert_resource(Gold(1000));
        let mut colors = Vec::new();
        for _ in 0..3 {
            app.insert_resource(Shop::selling_wand(Design::DEEP, 40));
            run_frames(&mut app, 1);
            let (lines, color) = card_shown(&mut app, Offer::Wand);
            assert_eq!(
                lines,
                [
                    "Deep wand",
                    "7 slots\nCast delay 0.3 s\nRecharge 1.2 s\nMana 120, +40/s",
                    "40 gold"
                ]
            );
            colors.push(color);
            click(&mut app, Offer::Wand);
        }
        assert_eq!(colors[0], colors[1]);
        assert_ne!(colors[1], colors[2]);
        assert_eq!(held(&mut app), 3);
        assert_eq!(rows_shown(&mut app).len(), 3);
        assert_eq!(*app.world().resource::<Gold>(), Gold(920));
    }

    #[test]
    fn a_heart_lasts_into_the_next_wave_but_not_into_the_next_run() {
        let mut app = at_the_workshop();
        app.insert_resource(Shop::selling(Item::Heart));
        app.insert_resource(Gold(Item::Heart.price()));
        click(&mut app, Offer::Item);
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(Phase::Fighting);
        run_frames(&mut app, 2);
        assert_eq!(health_readout(&mut app), "Health 120/120");

        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(Phase::Lost);
        run_frames(&mut app, 1);
        app.world_mut()
            .resource_mut::<NextState<Screen>>()
            .set(Screen::Gameplay);
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(Phase::Fighting);
        run_frames(&mut app, 2);
        assert_eq!(health_readout(&mut app), "Health 100/100");
    }

    #[test]
    fn the_break_shows_what_the_player_is_capable_of() {
        let mut app = at_the_workshop();
        assert_eq!(
            stats_shown(&mut app),
            "You: maximum health 100, speed 260, pick-up reach 16"
        );
        app.insert_resource(Gold(1000));
        for item in Item::ALL {
            app.insert_resource(Shop::selling(item));
            click(&mut app, Offer::Item);
        }
        run_frames(&mut app, 1);
        assert_eq!(
            stats_shown(&mut app),
            "You: maximum health 120, speed 286, pick-up reach 46"
        );
    }

    #[test]
    fn an_item_card_shows_its_offer_and_greys_out_when_the_gold_is_short() {
        let mut app = at_the_workshop();
        app.insert_resource(Shop::selling(Item::Magnet));
        app.insert_resource(Gold(8));
        run_frames(&mut app, 1);
        let (lines, affordable) = card_shown(&mut app, Offer::Item);
        assert_eq!(
            lines,
            ["Magnet", "Picks up gold from 30 further away", "8 gold"]
        );
        app.insert_resource(Gold(7));
        run_frames(&mut app, 1);
        let (still, short) = card_shown(&mut app, Offer::Item);
        assert_eq!(still, lines);
        assert_ne!(short, affordable);

        app.insert_resource(Gold(8));
        click(&mut app, Offer::Item);
        assert_eq!(card_shown(&mut app, Offer::Item).0, ["Sold"]);
    }

    #[test]
    fn five_gold_pay_for_two_rerolls_and_then_the_button_is_disabled() {
        let mut app = at_the_workshop();
        app.insert_resource(Shop::default());
        app.insert_resource(Gold(5));
        run_frames(&mut app, 1);
        let offers = [0, 1, 2]
            .map(Offer::Spell)
            .into_iter()
            .chain([Offer::Item, Offer::Wand]);
        let shelf = |app: &mut App| -> Vec<_> {
            offers
                .clone()
                .map(|offer| card_shown(app, offer).0)
                .collect()
        };
        let empty = shelf(&mut app);
        assert_eq!(reroll_shown(&mut app), ("Reroll (2 gold)".into(), false));

        press_reroll(&mut app);
        let first = shelf(&mut app);
        assert!(first.iter().zip(&empty).all(|(new, old)| new != old));
        assert_eq!(*app.world().resource::<Gold>(), Gold(3));
        assert_eq!(reroll_shown(&mut app), ("Reroll (3 gold)".into(), false));

        press_reroll(&mut app);
        let second = shelf(&mut app);
        assert_ne!(second, first);
        assert_eq!(*app.world().resource::<Gold>(), Gold(0));
        assert_eq!(reroll_shown(&mut app), ("Reroll (4 gold)".into(), true));

        press_reroll(&mut app);
        assert_eq!(shelf(&mut app), second);
        assert_eq!(*app.world().resource::<Gold>(), Gold(0));
    }

    #[test]
    fn enough_gold_enables_the_reroll_button_again() {
        let mut app = at_the_workshop();
        assert!(reroll_shown(&mut app).1);
        app.insert_resource(Gold(2));
        run_frames(&mut app, 1);
        assert!(!reroll_shown(&mut app).1);
    }

    fn point_at(app: &mut App, place: Entity) {
        let anchors: Vec<(Entity, bool)> = app
            .world_mut()
            .query_filtered::<(Entity, &ChildOf), With<Hovered>>()
            .iter(app.world())
            .map(|(anchor, parent)| (anchor, parent.parent() == place))
            .collect();
        for (anchor, hovered) in anchors {
            if app.world().get::<Hovered>(anchor) != Some(&Hovered(hovered)) {
                app.world_mut().entity_mut(anchor).insert(Hovered(hovered));
            }
        }
        run_frames(app, 30);
    }

    fn tooltip_shown(app: &mut App) -> Option<String> {
        let layer = app
            .world_mut()
            .query_filtered::<Entity, With<TooltipLayer>>()
            .iter(app.world())
            .next()?;
        let mut children = app.world_mut().query::<&Children>();
        let texts: Vec<String> = children
            .query(app.world())
            .iter_descendants(layer)
            .filter_map(|part| {
                let title = app.world().get::<Text>(part).map(|text| text.0.clone());
                title.or_else(|| Some(app.world().get::<TextSpan>(part)?.0.clone()))
            })
            .filter(|text| !text.is_empty())
            .collect();
        Some(texts.join("\n"))
    }

    const BOMB_TOOLTIP: &str = "Bomb\nProjectile\nSlow, explodes on hit\nDamage 25\nMana cost 10";

    #[test]
    fn pointing_at_a_spell_in_the_wand_or_the_bag_explains_it() {
        let mut app = at_the_workshop();
        app.world_mut()
            .resource_mut::<Bag>()
            .put(0, Some(Spell::Bomb));
        run_frames(&mut app, 1);
        assert_eq!(tooltip_shown(&mut app), None);
        let in_bag = entity_of(&mut app, Slot::Bag(0));
        point_at(&mut app, in_bag);
        assert_eq!(tooltip_shown(&mut app).as_deref(), Some(BOMB_TOOLTIP));

        let wand = wand(&mut app, 0);
        let in_wand = entity_of(&mut app, Slot::Wand(wand, 0));
        point_at(&mut app, in_wand);
        assert_eq!(
            tooltip_shown(&mut app).as_deref(),
            Some("Double cast\nMulticast\nCasts the next two spells together\nMana cost 2")
        );
    }

    #[test]
    fn pointing_at_a_spell_in_the_shop_explains_it_until_it_is_bought() {
        let mut app = at_the_workshop();
        app.insert_resource(Gold(1000));
        run_frames(&mut app, 1);
        let offered = app.world().resource::<Shop>().spells()[1].unwrap();
        let card = card_of(&mut app, Offer::Spell(1));
        point_at(&mut app, card);
        let shown = tooltip_shown(&mut app).unwrap();
        assert!(shown.starts_with(offered.name()));
        assert!(shown.ends_with(&format!("Mana cost {}", offered.mana_cost())));

        click(&mut app, Offer::Spell(1));
        assert_eq!(tooltip_shown(&mut app), None);
    }

    #[test]
    fn dragging_a_spell_closes_its_tooltip_and_opens_no_other_on_the_way() {
        let mut app = at_the_workshop();
        app.world_mut()
            .resource_mut::<Bag>()
            .put(0, Some(Spell::Bomb));
        run_frames(&mut app, 1);
        let from = entity_of(&mut app, Slot::Bag(0));
        point_at(&mut app, from);
        assert!(tooltip_shown(&mut app).is_some());

        let tile = app.world().get::<Children>(from).unwrap()[0];
        let mut pointers = PointerState::default();
        let entry = DragEntry {
            start_pos: Vec2::ZERO,
            latest_pos: Vec2::ZERO,
        };
        pointers
            .get_mut(PointerId::Mouse, PointerButton::Primary)
            .dragging
            .insert(tile, entry);
        app.insert_resource(pointers);
        run_frames(&mut app, 1);
        assert_eq!(tooltip_shown(&mut app), None);

        let wand = wand(&mut app, 0);
        let over = entity_of(&mut app, Slot::Wand(wand, 1));
        point_at(&mut app, over);
        assert_eq!(tooltip_shown(&mut app), None);

        app.insert_resource(PointerState::default());
        run_frames(&mut app, 30);
        assert!(tooltip_shown(&mut app).unwrap().starts_with("Spark"));
    }

    #[test]
    fn the_next_wave_button_resumes_the_fight() {
        let mut app = at_the_workshop();
        let button = app.world_mut().spawn_empty().observe(start_next_wave).id();
        app.world_mut().trigger(Activate { entity: button });
        run_frames(&mut app, 1);
        assert_eq!(*app.world().resource::<State<Phase>>(), Phase::Fighting);
    }
}
