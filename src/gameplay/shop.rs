//! What is for sale between two waves, and the rules of buying it.

use bevy::{prelude::*, time::Real};

use super::{Phase, bag::Bag, gold::Gold, spell::Spell};

const OFFERS: usize = 3;

pub struct ShopPlugin;

impl Plugin for ShopPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Shop>()
            .add_systems(OnEnter(Phase::Break), restock);
    }
}

/// The offers on the shelf, all replaced after every wave.
#[derive(Resource, Default)]
pub struct Shop([Option<Spell>; OFFERS]);

impl Shop {
    /// The offers in shelf order; a sold one leaves `None` in its place.
    pub fn offers(&self) -> &[Option<Spell>] {
        &self.0
    }

    /// Whether [`Self::buy`] would go through.
    pub fn can_buy(&self, offer: usize, gold: Gold, bag: &Bag) -> bool {
        self.0[offer].is_some_and(|spell| gold.0 >= spell.price()) && bag.free_place().is_some()
    }

    /// Pays for an offer and puts its spell in the bag. Changes nothing if the offer
    /// is sold, the gold is short or the bag is full.
    pub fn buy(&mut self, offer: usize, gold: &mut Gold, bag: &mut Bag) {
        if !self.can_buy(offer, *gold, bag) {
            return;
        }
        if let (Some(spell), Some(place)) = (self.0[offer].take(), bag.free_place()) {
            gold.0 -= spell.price();
            bag.put(place, Some(spell));
        }
    }
}

fn restock(time: Res<Time<Real>>, mut shop: ResMut<Shop>) {
    shop.0 = draw_offers(time.elapsed().as_nanos() as u64).map(Some);
}

fn draw_offers(seed: u64) -> [Spell; OFFERS] {
    std::array::from_fn(|place| {
        let roll = split_mix(seed.wrapping_add(split_mix(place as u64)));
        Spell::ALL[(roll % Spell::ALL.len() as u64) as usize]
    })
}

fn split_mix(value: u64) -> u64 {
    let mut z = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::testing::{playing, run_frames};

    fn shelf() -> Shop {
        Shop([Some(Spell::Spark), Some(Spell::DoubleCast), None])
    }

    #[test]
    fn buying_moves_the_spell_to_the_bag_for_its_price() {
        let (mut shop, mut bag) = (shelf(), Bag::default());
        let mut gold = Gold(Spell::DoubleCast.price() + 1);
        shop.buy(1, &mut gold, &mut bag);
        assert_eq!(gold, Gold(1));
        assert_eq!(bag.places()[0], Some(Spell::DoubleCast));
        assert_eq!(shop.offers(), [Some(Spell::Spark), None, None]);
    }

    #[test]
    fn too_little_gold_buys_nothing() {
        let (mut shop, mut bag) = (shelf(), Bag::default());
        let mut gold = Gold(Spell::Spark.price() - 1);
        shop.buy(0, &mut gold, &mut bag);
        assert_eq!(gold, Gold(Spell::Spark.price() - 1));
        assert_eq!(bag.free_place(), Some(0));
        assert_eq!(shop.offers()[0], Some(Spell::Spark));
    }

    #[test]
    fn a_full_bag_or_a_sold_offer_costs_nothing() {
        let (mut shop, mut bag) = (shelf(), Bag::default());
        let mut gold = Gold(1000);
        shop.buy(2, &mut gold, &mut bag);
        while let Some(place) = bag.free_place() {
            bag.put(place, Some(Spell::Spark));
        }
        shop.buy(0, &mut gold, &mut bag);
        assert_eq!(gold, Gold(1000));
        assert_eq!(shop.offers()[0], Some(Spell::Spark));
    }

    #[test]
    fn every_spell_is_offered_sooner_or_later_in_every_place() {
        for coarseness in [1, 100_000] {
            let draws: Vec<_> = (0..200).map(|i| draw_offers(i * coarseness)).collect();
            for place in 0..OFFERS {
                for spell in Spell::ALL {
                    assert!(draws.iter().any(|offers| offers[place] == spell));
                }
            }
        }
    }

    #[test]
    fn the_shelf_is_full_again_after_every_wave() {
        let mut app = playing(ShopPlugin);
        for _ in 0..2 {
            app.world_mut().resource_mut::<Shop>().0 = [None; OFFERS];
            app.world_mut()
                .resource_mut::<NextState<Phase>>()
                .set(Phase::Break);
            run_frames(&mut app, 1);
            let shop = app.world().resource::<Shop>();
            assert!(shop.offers().iter().all(Option::is_some));
            app.world_mut()
                .resource_mut::<NextState<Phase>>()
                .set(Phase::Fighting);
            run_frames(&mut app, 1);
        }
    }
}
