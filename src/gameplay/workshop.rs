//! The screen between two waves, where the player spends gold and arranges spells before
//! starting the next one.

use bevy::{
    feathers::{controls::FeathersButton, theme::ThemedText},
    picking::events::{
        PointerClick, PointerDrag, PointerDragDrop, PointerDragEnd, PointerDragStart,
    },
    prelude::*,
    ui_widgets::Activate,
};

use super::{
    Phase,
    bag::Bag,
    combat::Health,
    gold::Gold,
    items::Item,
    menus::{leave, panel},
    player::{Player, Stats},
    shop::Shop,
    spell::Spell,
    wand::Wand,
};

const SLOT_SIZE: f32 = 72.0;

pub struct WorkshopPlugin;

impl Plugin for WorkshopPlugin {
    fn build(&self, app: &mut App) {
        add_rows(app);
        app.add_systems(OnEnter(Phase::Break), show_workshop);
    }
}

fn add_rows(app: &mut App) {
    app.add_observer(lay_out_wand)
        .add_observer(lay_out_bag)
        .add_observer(lay_out_shop)
        .add_systems(
            Update,
            (fill_slots, fill_offers, update_stats_readout).run_if(in_state(Phase::Break)),
        );
}

#[derive(Component, Default, Clone)]
struct WandRow;

#[derive(Component, Default, Clone)]
struct BagRow;

#[derive(Component, Default, Clone)]
struct ShopRow;

#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Slot {
    Wand(usize),
    Bag(usize),
}

#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Offer {
    Spell(usize),
    Item,
}

#[derive(Component, Default, Clone)]
struct StatsReadout;

struct Card {
    name: &'static str,
    description: &'static str,
    price: u32,
    color: Color,
    affordable: bool,
}

#[derive(Component)]
struct SpellTile;

fn show_workshop(mut commands: Commands) {
    commands.spawn_scene(bsn! {
        DespawnOnExit<Phase>(Phase::Break)
        @panel(56.0)
        Children [
            Text("Wave survived")
            --
            @caption("")
            StatsReadout
            --
            @caption("Shop: click a spell or an item to buy it, items work at once")
            --
            ShopRow
            Node { column_gap: px(8) }
            --
            @caption("Wand: casts from left to right, drag spells to move them")
            --
            WandRow
            Node { column_gap: px(8) }
            --
            @caption("Bag: bought spells, not cast until dragged to the wand")
            --
            BagRow
            Node { column_gap: px(8) }
            --
            @FeathersButton { @caption: bsn! { Text("Next wave") ThemedText } }
            on(start_next_wave)
            --
            @FeathersButton { @caption: bsn! { Text("Leave run") ThemedText } }
            on(leave)
        ]
    });
}

fn start_next_wave(_: On<Activate>, mut next: ResMut<NextState<Phase>>) {
    next.set(Phase::Fighting);
}

fn caption(text: &'static str) -> impl Scene {
    bsn! {
        Text({text})
        TextFont { font_size: FontSize::Px(14.0) }
    }
}

fn lay_out_wand(row: On<Add<WandRow>>, wand: Single<&Wand>, mut commands: Commands) {
    for index in 0..wand.slots().len() {
        spawn_slot(&mut commands, row.entity, Slot::Wand(index));
    }
}

fn lay_out_bag(row: On<Add<BagRow>>, bag: Res<Bag>, mut commands: Commands) {
    for index in 0..bag.places().len() {
        spawn_slot(&mut commands, row.entity, Slot::Bag(index));
    }
}

fn spawn_slot(commands: &mut Commands, row: Entity, slot: Slot) {
    commands
        .spawn((
            slot,
            Node {
                width: px(SLOT_SIZE),
                height: px(SLOT_SIZE),
                border: px(2).all(),
                padding: px(4).all(),
                ..default()
            },
            BorderColor::all(Color::srgb(0.45, 0.45, 0.55)),
            BackgroundColor(Color::srgb(0.08, 0.08, 0.1)),
            ChildOf(row),
        ))
        .observe(drop_spell);
}

fn lay_out_shop(row: On<Add<ShopRow>>, shop: Res<Shop>, mut commands: Commands) {
    let spells = (0..shop.spells().len()).map(Offer::Spell);
    for offer in spells.chain([Offer::Item]) {
        commands
            .spawn((
                offer,
                Node {
                    width: percent(24),
                    height: px(108),
                    padding: px(8).all(),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(4),
                    ..default()
                },
                ChildOf(row.entity),
            ))
            .observe(buy_offer);
    }
}

fn fill_slots(
    wand: Single<Ref<Wand>>,
    bag: Res<Bag>,
    slots: Query<(Entity, Ref<Slot>)>,
    mut commands: Commands,
) {
    for (entity, slot) in &slots {
        if !wand.is_changed() && !bag.is_changed() && !slot.is_added() {
            continue;
        }
        commands.entity(entity).despawn_children();
        let spell = match *slot {
            Slot::Wand(index) => wand.slots()[index],
            Slot::Bag(index) => bag.places()[index],
        };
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
        };
        let mut place = commands.entity(entity);
        place.despawn_children();
        let Some(card) = card else {
            place.insert((
                BackgroundColor(Color::srgb(0.08, 0.08, 0.1)),
                children![card_text("Sold", 14.0, Color::srgb(0.6, 0.6, 0.6))],
            ));
            continue;
        };
        let (background, ink) = if card.affordable {
            (card.color, Color::BLACK)
        } else {
            (Color::srgb(0.2, 0.2, 0.22), Color::srgb(0.65, 0.65, 0.65))
        };
        place.insert((
            BackgroundColor(background),
            children![
                card_text(card.name, 16.0, ink),
                card_text(card.description, 12.0, ink),
                card_text(format!("{} gold", card.price), 14.0, ink),
            ],
        ));
    }
}

fn spell_card(spell: Spell, affordable: bool) -> Card {
    Card {
        name: spell.name(),
        description: spell.description(),
        price: spell.price(),
        color: tile_color(spell),
        affordable,
    }
}

fn item_card(item: Item, affordable: bool) -> Card {
    Card {
        name: item.name(),
        description: item.description(),
        price: item.price(),
        color: Color::srgb(0.9, 0.9, 0.85),
        affordable,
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

fn card_text(text: impl Into<String>, size: f32, color: Color) -> impl Bundle {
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

fn spell_tile(spell: Spell) -> impl Bundle {
    (
        SpellTile,
        Node {
            width: percent(100),
            height: percent(100),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(tile_color(spell)),
        children![(
            card_text(spell.name(), 13.0, Color::BLACK),
            TextLayout::justify(Justify::Center),
        )],
    )
}

fn tile_color(spell: Spell) -> Color {
    match spell {
        Spell::Spark => Color::srgb(1.0, 0.9, 0.4),
        Spell::Bomb => Color::srgb(1.0, 0.6, 0.3),
        Spell::DoubleCast => Color::srgb(0.5, 0.8, 1.0),
        Spell::DamageUp => Color::srgb(1.0, 0.5, 0.5),
        Spell::Bounce => Color::srgb(0.6, 0.9, 0.5),
        Spell::TriggerSpark => Color::srgb(0.8, 0.6, 1.0),
    }
}

fn lift_spell(start: On<PointerDragStart>, mut commands: Commands) {
    commands
        .entity(start.entity)
        .insert((Pickable::IGNORE, GlobalZIndex(1)));
}

fn carry_spell(drag: On<PointerDrag>, mut tiles: Query<&mut UiTransform>) {
    if let Ok(mut transform) = tiles.get_mut(drag.entity) {
        transform.translation = Val2::px(drag.distance.x, drag.distance.y);
    }
}

fn let_go_of_spell(end: On<PointerDragEnd>, mut commands: Commands) {
    if let Ok(mut tile) = commands.get_entity(end.entity) {
        tile.try_remove::<(Pickable, GlobalZIndex)>()
            .try_insert(UiTransform::default());
    }
}

fn drop_spell(
    drop: On<PointerDragDrop>,
    slots: Query<&Slot>,
    tiles: Query<&ChildOf, With<SpellTile>>,
    mut wand: Single<&mut Wand>,
    mut bag: ResMut<Bag>,
) {
    let from = tiles
        .get(drop.dropped)
        .and_then(|tile| slots.get(tile.parent()));
    if let (Ok(&from), Ok(&to)) = (from, slots.get(drop.entity)) {
        let mut put = |slot, spell| match slot {
            Slot::Wand(index) => wand.put(index, spell),
            Slot::Bag(index) => bag.put(index, spell),
        };
        let moved = put(from, None);
        let displaced = put(to, moved);
        if from != to {
            put(from, displaced);
        }
    }
}

fn buy_offer(
    click: On<PointerClick>,
    offers: Query<&Offer>,
    mut shop: ResMut<Shop>,
    mut gold: ResMut<Gold>,
    mut bag: ResMut<Bag>,
    player: Single<(&mut Health, &mut Stats), With<Player>>,
) {
    let (mut health, mut stats) = player.into_inner();
    match offers.get(click.entity) {
        Ok(&Offer::Spell(place)) => shop.buy_spell(place, &mut gold, &mut bag),
        Ok(Offer::Item) => shop.buy_item(&mut gold, &mut health, &mut stats),
        Err(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use bevy::{
        camera::NormalizedRenderTarget,
        picking::{
            backend::HitData,
            events::Pointer,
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
            wand::WandPlugin,
            waves::WavesPlugin,
        },
        screens::Screen,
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
            add_rows,
        ));
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(Phase::Break);
        app.world_mut().spawn(WandRow);
        app.world_mut().spawn(BagRow);
        app.world_mut().spawn(ShopRow);
        app.world_mut().spawn((StatsReadout, Text::default()));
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

    fn shown(app: &mut App) -> Vec<Option<String>> {
        let count = wand_slots(app).len();
        (0..count)
            .map(|index| {
                let slot = entity_of(app, Slot::Wand(index));
                let tile = *app.world().get::<Children>(slot)?.first()?;
                let label = *app.world().get::<Children>(tile)?.first()?;
                Some(app.world().get::<Text>(label)?.0.clone())
            })
            .collect()
    }

    fn wand_slots(app: &mut App) -> Vec<Option<Spell>> {
        app.world_mut()
            .query::<&Wand>()
            .single(app.world())
            .unwrap()
            .slots()
            .to_vec()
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
        let from = entity_of(app, from);
        let entity = entity_of(app, to);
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

    fn item_card_shown(app: &mut App) -> (Vec<String>, Color) {
        let card = card_of(app, Offer::Item);
        let lines = app.world().get::<Children>(card).unwrap().iter();
        (
            lines
                .map(|line| app.world().get::<Text>(line).unwrap().0.clone())
                .collect(),
            app.world().get::<BackgroundColor>(card).unwrap().0,
        )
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

    #[test]
    fn dropping_a_spell_on_an_empty_slot_moves_it() {
        let mut app = at_the_workshop();
        drag(&mut app, Slot::Wand(0), Slot::Wand(3));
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
        drag(&mut app, Slot::Wand(0), Slot::Wand(1));
        assert_eq!(
            wand_slots(&mut app)[..2],
            [Some(Spell::Spark), Some(Spell::DoubleCast)]
        );
    }

    #[test]
    fn dropping_a_spell_back_on_its_own_slot_keeps_it() {
        let mut app = at_the_workshop();
        let before = wand_slots(&mut app);
        drag(&mut app, Slot::Wand(0), Slot::Wand(0));
        assert_eq!(wand_slots(&mut app), before);
    }

    #[test]
    fn a_clicked_offer_is_bought_and_can_be_dragged_into_the_wand() {
        let mut app = at_the_workshop();
        app.insert_resource(Gold(1000));
        let offered = app.world().resource::<Shop>().spells()[1];
        click(&mut app, Offer::Spell(1));
        assert_eq!(app.world().resource::<Bag>().places()[0], offered);
        assert!(app.world().resource::<Gold>().0 < 1000);

        drag(&mut app, Slot::Bag(0), Slot::Wand(3));
        assert_eq!(wand_slots(&mut app)[3], offered);
        assert_eq!(app.world().resource::<Bag>().places()[0], None);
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
        let (lines, affordable) = item_card_shown(&mut app);
        assert_eq!(
            lines,
            ["Magnet", "Picks up gold from 30 further away", "8 gold"]
        );
        app.insert_resource(Gold(7));
        run_frames(&mut app, 1);
        let (still, short) = item_card_shown(&mut app);
        assert_eq!(still, lines);
        assert_ne!(short, affordable);

        app.insert_resource(Gold(8));
        click(&mut app, Offer::Item);
        assert_eq!(item_card_shown(&mut app).0, ["Sold"]);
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
