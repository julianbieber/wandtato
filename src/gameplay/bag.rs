//! Spells the player owns but has not put in a wand.

use bevy::prelude::*;

use super::spell::Spell;
use crate::screens::Screen;

const SIZE: usize = 6;

pub struct BagPlugin;

impl Plugin for BagPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Bag>()
            .add_systems(OnEnter(Screen::Gameplay), empty_bag);
    }
}

/// A fixed row of places for spells. Kept for the whole run, and empty when a new run
/// starts.
#[derive(Resource, Default)]
pub struct Bag([Option<Spell>; SIZE]);

impl Bag {
    pub fn places(&self) -> &[Option<Spell>] {
        &self.0
    }

    /// Puts `spell` in a place, or empties it, and returns what was there. Panics if
    /// there is no such place.
    pub fn put(&mut self, place: usize, spell: Option<Spell>) -> Option<Spell> {
        std::mem::replace(&mut self.0[place], spell)
    }

    /// The first empty place, or `None` if the bag is full.
    pub fn free_place(&self) -> Option<usize> {
        self.0.iter().position(Option::is_none)
    }
}

fn empty_bag(mut bag: ResMut<Bag>) {
    *bag = Bag::default();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::testing::{playing, run_frames};

    #[test]
    fn a_new_run_starts_with_an_empty_bag() {
        let mut app = playing(BagPlugin);
        app.world_mut()
            .resource_mut::<Bag>()
            .put(2, Some(Spell::Spark));
        app.world_mut()
            .resource_mut::<NextState<Screen>>()
            .set(Screen::Gameplay);
        run_frames(&mut app, 1);
        assert!(
            app.world()
                .resource::<Bag>()
                .places()
                .iter()
                .all(Option::is_none)
        );
    }
}
