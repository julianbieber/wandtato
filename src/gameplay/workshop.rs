//! The screen between two waves, where the player buys spells and arranges them before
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
    gold::Gold,
    menus::{leave, panel},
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
            (fill_slots, fill_offers).run_if(in_state(Phase::Break)),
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

#[derive(Component)]
struct Offer(usize);

#[derive(Component)]
struct SpellTile;

fn show_workshop(mut commands: Commands) {
    commands.spawn_scene(bsn! {
        DespawnOnExit<Phase>(Phase::Break)
        @panel(56.0)
        Children [
            Text("Wave survived")
            --
            @caption("Shop: click a spell to buy it")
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
    for index in 0..shop.offers().len() {
        commands
            .spawn((
                Offer(index),
                Node {
                    width: percent(32),
                    height: px(96),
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
        let mut card = commands.entity(entity);
        card.despawn_children();
        let Some(spell) = shop.offers()[offer.0] else {
            card.insert((
                BackgroundColor(Color::srgb(0.08, 0.08, 0.1)),
                children![card_text("Sold", 14.0, Color::srgb(0.6, 0.6, 0.6))],
            ));
            continue;
        };
        let (background, ink) = if shop.can_buy(offer.0, *gold, &bag) {
            (tile_color(spell), Color::BLACK)
        } else {
            (Color::srgb(0.2, 0.2, 0.22), Color::srgb(0.65, 0.65, 0.65))
        };
        card.insert((
            BackgroundColor(background),
            children![
                card_text(spell.name(), 16.0, ink),
                card_text(spell.description(), 12.0, ink),
                card_text(format!("{} gold", spell.price()), 14.0, ink),
            ],
        ));
    }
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
) {
    if let Ok(offer) = offers.get(click.entity) {
        shop.buy(offer.0, &mut gold, &mut bag);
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
    use crate::gameplay::{
        bag::BagPlugin,
        gold::GoldPlugin,
        player::PlayerPlugin,
        shop::ShopPlugin,
        testing::{playing, run_frames},
        wand::WandPlugin,
    };

    fn at_the_workshop() -> App {
        let mut app = playing((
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
        let offered = app.world().resource::<Shop>().offers()[1];
        let entity = app
            .world_mut()
            .query::<(Entity, &Offer)>()
            .iter(app.world())
            .find(|(_, offer)| offer.0 == 1)
            .unwrap()
            .0;
        app.world_mut().trigger(PointerClick {
            entity,
            pointer: mouse(),
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
            duration: std::time::Duration::ZERO,
            count: 1,
        });
        run_frames(&mut app, 1);
        assert_eq!(app.world().resource::<Bag>().places()[0], offered);
        assert!(app.world().resource::<Gold>().0 < 1000);

        drag(&mut app, Slot::Bag(0), Slot::Wand(3));
        assert_eq!(wand_slots(&mut app)[3], offered);
        assert_eq!(app.world().resource::<Bag>().places()[0], None);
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
