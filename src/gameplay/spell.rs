//! Spells, and the rules by which a row of them in slots turns into casts. Knows
//! nothing of the world a cast happens in.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spell {
    Spark,
    DoubleCast,
}

impl Spell {
    pub const ALL: [Self; 2] = [Self::Spark, Self::DoubleCast];

    pub fn name(self) -> &'static str {
        match self {
            Self::Spark => "Spark",
            Self::DoubleCast => "Double cast",
        }
    }

    /// What the spell does, in a few words for the player.
    pub fn description(self) -> &'static str {
        match self {
            Self::Spark => "Fast, cheap, low damage",
            Self::DoubleCast => "Casts the next two spells together",
        }
    }

    /// The price in gold.
    pub fn price(self) -> u32 {
        match self {
            Self::Spark => 5,
            Self::DoubleCast => 10,
        }
    }

    fn mana_cost(self) -> f32 {
        match self {
            Self::Spark => 5.0,
            Self::DoubleCast => 2.0,
        }
    }
}

/// A projectile a cast releases, before it has a place or a direction.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shot {
    pub speed: f32,
    pub damage: f32,
    pub radius: f32,
}

const SPARK: Shot = Shot {
    speed: 600.0,
    damage: 10.0,
    radius: 4.0,
};

/// Everything a single cast does.
#[derive(Clone, PartialEq, Debug)]
pub struct Cast {
    /// Released together, in slot order. Empty if no projectile was left to cast.
    pub shots: Vec<Shot>,
    /// The cost of every spell the cast consumed.
    pub mana_cost: f32,
    /// The slot of the first spell left for the following cast, or `None` if this
    /// cast used up the last one.
    pub next: Option<usize>,
}

/// The cast that starts at slot `from`. A multicast that finds fewer spells than it
/// asks for casts those there are. `None` if there is no spell at or after `from`.
pub fn next_cast(slots: &[Option<Spell>], from: usize) -> Option<Cast> {
    let mut spells = slots
        .iter()
        .enumerate()
        .skip(from)
        .filter_map(|(slot, spell)| spell.map(|spell| (slot, spell)))
        .peekable();
    spells.peek()?;

    let mut shots = Vec::new();
    let mut mana_cost = 0.0;
    let mut wanted = 1;
    while wanted > 0
        && let Some((_, spell)) = spells.next()
    {
        wanted -= 1;
        mana_cost += spell.mana_cost();
        match spell {
            Spell::Spark => shots.push(SPARK),
            Spell::DoubleCast => wanted += 2,
        }
    }
    Some(Cast {
        shots,
        mana_cost,
        next: spells.peek().map(|(slot, _)| *slot),
    })
}

#[cfg(test)]
mod tests {
    use super::{Spell::*, *};

    fn casts(slots: &[Option<Spell>]) -> Vec<(usize, f32)> {
        let mut casts = Vec::new();
        let mut from = Some(0);
        while let Some(cast) = from.and_then(|from| next_cast(slots, from)) {
            casts.push((cast.shots.len(), cast.mana_cost));
            from = cast.next;
        }
        casts
    }

    #[test]
    fn spells_are_cast_one_by_one_from_the_left() {
        assert_eq!(
            next_cast(&[Some(Spark), Some(Spark)], 0),
            Some(Cast {
                shots: vec![SPARK],
                mana_cost: 5.0,
                next: Some(1),
            })
        );
        assert_eq!(casts(&[Some(Spark), Some(Spark)]), [(1, 5.0), (1, 5.0)]);
    }

    #[test]
    fn double_cast_casts_the_next_two_together() {
        assert_eq!(
            casts(&[Some(DoubleCast), Some(Spark), Some(Spark), Some(Spark)]),
            [(2, 12.0), (1, 5.0)]
        );
    }

    #[test]
    fn empty_slots_are_skipped() {
        assert_eq!(
            casts(&[None, Some(DoubleCast), None, Some(Spark), Some(Spark), None]),
            [(2, 12.0)]
        );
    }

    #[test]
    fn a_double_cast_short_of_spells_casts_what_is_left() {
        assert_eq!(casts(&[Some(DoubleCast), Some(Spark)]), [(1, 7.0)]);
        assert_eq!(casts(&[Some(DoubleCast)]), [(0, 2.0)]);
    }

    #[test]
    fn a_double_cast_within_a_double_cast_adds_its_own_two() {
        assert_eq!(
            casts(&[
                Some(DoubleCast),
                Some(DoubleCast),
                Some(Spark),
                Some(Spark),
                Some(Spark),
                Some(Spark),
            ]),
            [(3, 19.0), (1, 5.0)]
        );
    }

    #[test]
    fn no_spells_make_no_cast() {
        assert_eq!(next_cast(&[], 0), None);
        assert_eq!(next_cast(&[None, None], 0), None);
        assert_eq!(next_cast(&[Some(Spark), None], 1), None);
    }
}
