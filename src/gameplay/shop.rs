//! What is for sale between two waves, and the rules of buying and selling.

use bevy::{prelude::*, time::Real};

use super::{
    Phase,
    bag::Bag,
    combat::Health,
    gold::Gold,
    items::Item,
    player::Stats,
    spell::Spell,
    wand::{Design, MOST_WANDS},
};

const SPELLS: usize = 3;
const FIRST_REROLL: u32 = 2;
const WANDS: [WandOffer; 2] = [
    WandOffer {
        design: Design::QUICK,
        price: 25,
    },
    WandOffer {
        design: Design::DEEP,
        price: 40,
    },
];

pub struct ShopPlugin;

impl Plugin for ShopPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Shop>()
            .add_systems(OnEnter(Phase::Break), restock);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct WandOffer {
    pub design: Design,
    /// In gold.
    pub price: u32,
}

/// The offers on the shelf, all replaced after every wave and by every reroll.
#[derive(Resource, Default)]
pub struct Shop {
    spells: [Option<Spell>; SPELLS],
    item: Option<Item>,
    wand: Option<WandOffer>,
    seed: u64,
    rerolls: u32,
}

impl Shop {
    /// The spells in shelf order; a sold one leaves `None` in its place.
    pub fn spells(&self) -> &[Option<Spell>] {
        &self.spells
    }

    /// The item, or `None` once it is sold.
    pub fn item(&self) -> Option<Item> {
        self.item
    }

    /// The wand, or `None` once it is sold.
    pub fn wand(&self) -> Option<WandOffer> {
        self.wand
    }

    /// In gold. Rises with every reroll and starts over after the next wave.
    pub fn reroll_price(&self) -> u32 {
        FIRST_REROLL + self.rerolls
    }

    /// Whether [`Self::reroll`] would go through.
    pub fn can_reroll(&self, gold: Gold) -> bool {
        gold.0 >= self.reroll_price()
    }

    /// Whether [`Self::buy_spell`] would go through.
    pub fn can_buy_spell(&self, place: usize, gold: Gold, bag: &Bag) -> bool {
        self.spells[place].is_some_and(|spell| gold.0 >= spell.price())
            && bag.free_place().is_some()
    }

    /// Whether [`Self::buy_item`] would go through.
    pub fn can_buy_item(&self, gold: Gold) -> bool {
        self.item.is_some_and(|item| gold.0 >= item.price())
    }

    /// Whether [`Self::buy_wand`] would go through for a player who holds `held` wands.
    pub fn can_buy_wand(&self, gold: Gold, held: usize) -> bool {
        held < MOST_WANDS && self.wand.is_some_and(|wand| gold.0 >= wand.price)
    }

    /// Pays for a spell and puts it in the bag. Changes nothing if the spell is sold,
    /// the gold is short or the bag is full.
    pub fn buy_spell(&mut self, place: usize, gold: &mut Gold, bag: &mut Bag) {
        if !self.can_buy_spell(place, *gold, bag) {
            return;
        }
        if let (Some(spell), Some(free)) = (self.spells[place].take(), bag.free_place()) {
            gold.0 -= spell.price();
            bag.put(free, Some(spell));
        }
    }

    /// Pays for the item and applies it to the body. Changes nothing if the item is
    /// sold or the gold is short.
    pub fn buy_item(&mut self, gold: &mut Gold, health: &mut Health, stats: &mut Stats) {
        if !self.can_buy_item(*gold) {
            return;
        }
        if let Some(item) = self.item.take() {
            gold.0 -= item.price();
            item.apply(health, stats);
        }
    }

    /// Pays for the wand and returns its design, for the caller to hand the wand over.
    /// Changes nothing and returns `None` if the wand is sold, the gold is short or
    /// `held` wands are already the most a player may hold.
    pub fn buy_wand(&mut self, gold: &mut Gold, held: usize) -> Option<Design> {
        if !self.can_buy_wand(*gold, held) {
            return None;
        }
        let wand = self.wand.take()?;
        gold.0 -= wand.price;
        Some(wand.design)
    }

    /// Pays for a new shelf, never the one it replaces, with every sold offer filled
    /// again. Changes nothing if the gold is short.
    pub fn reroll(&mut self, gold: &mut Gold) {
        if !self.can_reroll(*gold) {
            return;
        }
        gold.0 -= self.reroll_price();
        let mut next = draw_shelf(split_mix(self.seed));
        while next.offers() == self.offers() {
            next = draw_shelf(split_mix(next.seed));
        }
        next.rerolls = self.rerolls + 1;
        *self = next;
    }

    fn offers(&self) -> ([Option<Spell>; SPELLS], Option<Item>, Option<WandOffer>) {
        (self.spells, self.item, self.wand)
    }

    #[cfg(test)]
    pub fn selling_wand(design: Design, price: u32) -> Self {
        Self {
            wand: Some(WandOffer { design, price }),
            ..default()
        }
    }

    #[cfg(test)]
    pub fn selling(item: Item) -> Self {
        Self {
            item: Some(item),
            ..default()
        }
    }
}

/// What [`sell_spell`] pays for a spell, in gold.
pub fn resale_value(spell: Spell) -> u32 {
    spell.price() / 2
}

/// Pays for a spell the caller has already taken from the player.
pub fn sell_spell(spell: Spell, gold: &mut Gold) {
    gold.0 += resale_value(spell);
}

/// Insert it before a run starts to have every shelf of the run follow from one number,
/// rerolls included. Without it the offers differ from run to run.
#[derive(Resource)]
pub struct OfferSeed {
    seed: u64,
    shelves: u64,
}

impl OfferSeed {
    pub fn new(seed: u64) -> Self {
        Self { seed, shelves: 0 }
    }

    fn next_shelf(&mut self) -> u64 {
        self.shelves += 1;
        split_mix(split_mix(self.seed).wrapping_add(self.shelves))
    }
}

fn restock(time: Res<Time<Real>>, fixed: Option<ResMut<OfferSeed>>, mut shop: ResMut<Shop>) {
    *shop = draw_shelf(match fixed {
        Some(mut fixed) => fixed.next_shelf(),
        None => time.elapsed().as_nanos() as u64,
    });
}

fn draw_shelf(seed: u64) -> Shop {
    Shop {
        spells: std::array::from_fn(|place| Some(draw(&Spell::ALL, seed, place))),
        item: Some(draw(&Item::ALL, seed, SPELLS)),
        wand: Some(draw(&WANDS, seed, SPELLS + 1)),
        seed,
        rerolls: 0,
    }
}

fn draw<T: Copy>(from: &[T], seed: u64, place: usize) -> T {
    let roll = split_mix(seed.wrapping_add(split_mix(place as u64)));
    from[(roll % from.len() as u64) as usize]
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
        Shop {
            spells: [Some(Spell::Spark), Some(Spell::DoubleCast), None],
            item: Some(Item::Heart),
            wand: Some(WANDS[0]),
            ..default()
        }
    }

    #[test]
    fn buying_moves_the_spell_to_the_bag_for_its_price() {
        let (mut shop, mut bag) = (shelf(), Bag::default());
        let mut gold = Gold(Spell::DoubleCast.price() + 1);
        shop.buy_spell(1, &mut gold, &mut bag);
        assert_eq!(gold, Gold(1));
        assert_eq!(bag.places()[0], Some(Spell::DoubleCast));
        assert_eq!(shop.spells(), [Some(Spell::Spark), None, None]);
    }

    #[test]
    fn too_little_gold_buys_nothing() {
        let (mut shop, mut bag) = (shelf(), Bag::default());
        let mut gold = Gold(Spell::Spark.price() - 1);
        shop.buy_spell(0, &mut gold, &mut bag);
        assert_eq!(gold, Gold(Spell::Spark.price() - 1));
        assert_eq!(bag.free_place(), Some(0));
        assert_eq!(shop.spells()[0], Some(Spell::Spark));
    }

    #[test]
    fn a_full_bag_or_a_sold_offer_costs_nothing() {
        let (mut shop, mut bag) = (shelf(), Bag::default());
        let mut gold = Gold(1000);
        shop.buy_spell(2, &mut gold, &mut bag);
        while let Some(place) = bag.free_place() {
            bag.put(place, Some(Spell::Spark));
        }
        shop.buy_spell(0, &mut gold, &mut bag);
        assert_eq!(gold, Gold(1000));
        assert_eq!(shop.spells()[0], Some(Spell::Spark));
    }

    #[test]
    fn a_sold_spell_pays_half_its_price_rounded_down() {
        for (spell, paid) in [(Spell::Bomb, 6), (Spell::Spark, 2)] {
            let mut gold = Gold(1);
            sell_spell(spell, &mut gold);
            assert_eq!(gold, Gold(1 + paid));
        }
    }

    #[test]
    fn an_item_is_sold_once_and_works_at_once() {
        let mut shop = shelf();
        let (mut health, mut stats) = (Health::full(100.0), Stats::default());
        let mut gold = Gold(2 * Item::Heart.price());
        for _ in 0..2 {
            shop.buy_item(&mut gold, &mut health, &mut stats);
            assert_eq!(gold, Gold(Item::Heart.price()));
            assert_eq!(health, Health::full(120.0));
            assert_eq!(shop.item(), None);
        }
        assert_eq!(shop.spells(), shelf().spells());
    }

    #[test]
    fn too_little_gold_buys_no_item() {
        let mut shop = shelf();
        let (mut health, mut stats) = (Health::full(100.0), Stats::default());
        let mut gold = Gold(Item::Heart.price() - 1);
        shop.buy_item(&mut gold, &mut health, &mut stats);
        assert_eq!(gold, Gold(Item::Heart.price() - 1));
        assert_eq!(health, Health::full(100.0));
        assert_eq!(shop.item(), Some(Item::Heart));
    }

    #[test]
    fn a_wand_is_sold_once_for_its_price() {
        let mut shop = shelf();
        let mut gold = Gold(2 * WANDS[0].price);
        assert_eq!(shop.buy_wand(&mut gold, 1), Some(Design::QUICK));
        assert_eq!(shop.buy_wand(&mut gold, 2), None);
        assert_eq!(gold, Gold(WANDS[0].price));
        assert_eq!(shop.wand(), None);
        assert_eq!(shop.spells(), shelf().spells());
    }

    #[test]
    fn too_little_gold_or_three_wands_held_buys_no_wand() {
        for (gold, held) in [(WANDS[0].price - 1, 1), (1000, 3)] {
            let (mut shop, mut purse) = (shelf(), Gold(gold));
            assert_eq!(shop.buy_wand(&mut purse, held), None);
            assert_eq!(purse, Gold(gold));
            assert_eq!(shop.wand(), Some(WANDS[0]));
        }
    }

    #[test]
    fn each_reroll_fills_a_new_shelf_and_costs_one_more_than_the_last() {
        for seed in 0..5000 {
            let mut shop = draw_shelf(seed);
            let mut gold = Gold(5);
            for left in [3, 0] {
                let before = shop.offers();
                shop.reroll(&mut gold);
                assert_eq!(gold, Gold(left));
                assert_ne!(shop.offers(), before);
            }
            assert!(!shop.can_reroll(gold));
        }
    }

    #[test]
    fn a_reroll_replaces_sold_offers() {
        let mut shop = Shop::default();
        shop.reroll(&mut Gold(2));
        assert!(shop.spells().iter().all(Option::is_some));
        assert!(shop.item().is_some());
        assert!(shop.wand().is_some());
    }

    #[test]
    fn too_little_gold_rerolls_nothing() {
        let mut shop = shelf();
        let mut gold = Gold(1);
        shop.reroll(&mut gold);
        assert_eq!(gold, Gold(1));
        assert_eq!(shop.offers(), shelf().offers());
        assert_eq!(shop.reroll_price(), 2);
    }

    #[test]
    fn the_same_seed_rerolls_to_the_same_shelves() {
        let [mut one, mut other] = [draw_shelf(7), draw_shelf(7)];
        for _ in 0..5 {
            one.reroll(&mut Gold(100));
            other.reroll(&mut Gold(100));
            assert_eq!(one.offers(), other.offers());
        }
    }

    fn shelves_of_two_breaks(seed: u64) -> [Shop; 2] {
        let mut app = playing(ShopPlugin);
        app.insert_resource(OfferSeed::new(seed));
        [(); 2].map(|()| {
            for next in [Phase::Break, Phase::Fighting] {
                app.world_mut().resource_mut::<NextState<Phase>>().set(next);
                run_frames(&mut app, 1);
            }
            std::mem::take(&mut *app.world_mut().resource_mut::<Shop>())
        })
    }

    #[test]
    fn a_run_with_a_seed_has_the_same_shelves_every_time() {
        for seed in 0..20 {
            let [first, second] = shelves_of_two_breaks(seed);
            let [first_again, second_again] = shelves_of_two_breaks(seed);
            assert_eq!(first.offers(), first_again.offers());
            assert_eq!(second.offers(), second_again.offers());
        }
    }

    #[test]
    fn the_shelves_of_a_run_with_a_seed_differ_by_break_and_by_seed() {
        let shelves: Vec<_> = (0..20).flat_map(shelves_of_two_breaks).collect();
        for (index, shelf) in shelves.iter().enumerate() {
            assert!(
                shelves[..index]
                    .iter()
                    .all(|other| other.seed != shelf.seed)
            );
        }
        assert!(
            shelves
                .iter()
                .any(|shelf| shelf.offers() != shelves[0].offers())
        );
    }

    #[test]
    fn rerolls_start_cheap_again_in_the_next_break() {
        let mut app = playing(ShopPlugin);
        for _ in 0..2 {
            app.world_mut()
                .resource_mut::<NextState<Phase>>()
                .set(Phase::Break);
            run_frames(&mut app, 1);
            let mut shop = app.world_mut().resource_mut::<Shop>();
            assert_eq!(shop.reroll_price(), 2);
            shop.reroll(&mut Gold(2));
            assert_eq!(shop.reroll_price(), 3);
            app.world_mut()
                .resource_mut::<NextState<Phase>>()
                .set(Phase::Fighting);
            run_frames(&mut app, 1);
        }
    }

    #[test]
    fn every_wand_is_offered_sooner_or_later() {
        for coarseness in [1, 100_000] {
            for wand in WANDS {
                assert!((0..200).any(|i| draw_shelf(i * coarseness).wand == Some(wand)));
            }
        }
    }

    #[test]
    fn every_spell_is_offered_sooner_or_later_in_every_place() {
        for coarseness in [1, 100_000] {
            let draws: Vec<_> = (0..200).map(|i| draw_shelf(i * coarseness)).collect();
            for place in 0..SPELLS {
                for spell in Spell::ALL {
                    assert!(draws.iter().any(|shop| shop.spells[place] == Some(spell)));
                }
            }
        }
    }

    #[test]
    fn every_item_is_offered_sooner_or_later() {
        for coarseness in [1, 100_000] {
            for item in Item::ALL {
                assert!((0..200).any(|i| draw_shelf(i * coarseness).item == Some(item)));
            }
        }
    }

    #[test]
    fn the_shelf_is_full_again_after_every_wave() {
        let mut app = playing(ShopPlugin);
        for _ in 0..2 {
            app.insert_resource(Shop::default());
            app.world_mut()
                .resource_mut::<NextState<Phase>>()
                .set(Phase::Break);
            run_frames(&mut app, 1);
            let shop = app.world().resource::<Shop>();
            assert!(shop.spells().iter().all(Option::is_some));
            assert!(shop.item().is_some());
            assert!(shop.wand().is_some());
            app.world_mut()
                .resource_mut::<NextState<Phase>>()
                .set(Phase::Fighting);
            run_frames(&mut app, 1);
        }
    }
}
