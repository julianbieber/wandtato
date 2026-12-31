//! The screen between two waves, where the player changes their wand before starting
//! the next one.

use bevy::{
    feathers::{controls::FeathersButton, theme::ThemedText},
    picking::events::{PointerDrag, PointerDragDrop, PointerDragEnd, PointerDragStart},
    prelude::*,
    ui_widgets::Activate,
};

use super::{
    Phase,
    menus::{leave, panel},
    spell::Spell,
    wand::Wand,
};

const SLOT_SIZE: f32 = 72.0;

pub struct WorkshopPlugin;

impl Plugin for WorkshopPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(lay_out_wand)
            .add_systems(OnEnter(Phase::Break), show_workshop)
            .add_systems(Update, fill_slots.run_if(in_state(Phase::Break)));
    }
}

#[derive(Component, Default, Clone)]
struct WandRow;

#[derive(Component, Clone, Copy)]
struct Slot(usize);

#[derive(Component)]
struct SpellTile;

fn show_workshop(mut commands: Commands) {
    commands.spawn_scene(bsn! {
        DespawnOnExit<Phase>(Phase::Break)
        @panel(50.0)
        Children [
            Text("Wave survived")
            --
            Text("Your wand casts from left to right. Drag a spell to another slot to move it.")
            TextFont { font_size: FontSize::Px(14.0) }
            --
            WandRow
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

fn lay_out_wand(row: On<Add<WandRow>>, wand: Single<&Wand>, mut commands: Commands) {
    for index in 0..wand.slots().len() {
        commands
            .spawn((
                Slot(index),
                Node {
                    width: px(SLOT_SIZE),
                    height: px(SLOT_SIZE),
                    border: px(2).all(),
                    padding: px(4).all(),
                    ..default()
                },
                BorderColor::all(Color::srgb(0.45, 0.45, 0.55)),
                BackgroundColor(Color::srgb(0.08, 0.08, 0.1)),
                ChildOf(row.entity),
            ))
            .observe(drop_spell);
    }
}

fn fill_slots(wand: Single<Ref<Wand>>, slots: Query<(Entity, Ref<Slot>)>, mut commands: Commands) {
    for (entity, slot) in &slots {
        if !wand.is_changed() && !slot.is_added() {
            continue;
        }
        commands.entity(entity).despawn_children();
        if let Some(spell) = wand.slots()[slot.0] {
            commands
                .spawn((spell_tile(spell), ChildOf(entity)))
                .observe(lift_spell)
                .observe(carry_spell)
                .observe(let_go_of_spell);
        }
    }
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
            Text::new(spell.name()),
            TextFont {
                font_size: FontSize::Px(13.0),
                ..default()
            },
            TextLayout::justify(Justify::Center),
            TextColor(Color::BLACK),
            Pickable::IGNORE,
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
) {
    let from = tiles
        .get(drop.dropped)
        .and_then(|tile| slots.get(tile.parent()));
    if let (Ok(from), Ok(to)) = (from, slots.get(drop.entity)) {
        wand.swap_slots(from.0, to.0);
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
        player::PlayerPlugin,
        testing::{playing, run_frames},
        wand::WandPlugin,
    };

    fn at_the_workshop() -> App {
        let mut app = playing((PlayerPlugin, WandPlugin, |app: &mut App| {
            app.add_observer(lay_out_wand)
                .add_systems(Update, fill_slots.run_if(in_state(Phase::Break)));
        }));
        app.world_mut()
            .resource_mut::<NextState<Phase>>()
            .set(Phase::Break);
        app.world_mut().spawn(WandRow);
        run_frames(&mut app, 2);
        app
    }

    fn slot(app: &mut App, index: usize) -> Entity {
        app.world_mut()
            .query::<(Entity, &Slot)>()
            .iter(app.world())
            .find(|(_, slot)| slot.0 == index)
            .unwrap()
            .0
    }

    fn shown(app: &mut App) -> Vec<Option<String>> {
        let count = wand_slots(app).len();
        (0..count)
            .map(|index| {
                let slot = slot(app, index);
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

    fn drag(app: &mut App, from: usize, to: usize) {
        let from = slot(app, from);
        let entity = slot(app, to);
        let dropped = app.world().get::<Children>(from).unwrap()[0];
        app.world_mut().trigger(PointerDragDrop {
            entity,
            pointer: Pointer::new(
                PointerId::Mouse,
                Location {
                    target: NormalizedRenderTarget::None {
                        width: 1,
                        height: 1,
                    },
                    position: Vec2::ZERO,
                },
            ),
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
        drag(&mut app, 0, 3);
        assert_eq!(
            wand_slots(&mut app)[..4],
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
        drag(&mut app, 0, 1);
        assert_eq!(
            wand_slots(&mut app)[..2],
            [Some(Spell::Spark), Some(Spell::DoubleCast)]
        );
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
