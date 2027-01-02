//! Spells, and the rules by which a row of them in slots turns into casts. Knows
//! nothing of the world a cast happens in.

use std::mem;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spell {
    Spark,
    Bomb,
    OilFlask,
    WaterFlask,
    FrostShard,
    Lightning,
    Gust,
    DoubleCast,
    TripleCast,
    DamageUp,
    Bounce,
    Pierce,
    Homing,
    FireTrail,
    TriggerSpark,
}

impl Spell {
    pub const ALL: [Self; 15] = [
        Self::Spark,
        Self::Bomb,
        Self::OilFlask,
        Self::WaterFlask,
        Self::FrostShard,
        Self::Lightning,
        Self::Gust,
        Self::DoubleCast,
        Self::TripleCast,
        Self::DamageUp,
        Self::Bounce,
        Self::Pierce,
        Self::Homing,
        Self::FireTrail,
        Self::TriggerSpark,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Spark => "Spark",
            Self::Bomb => "Bomb",
            Self::OilFlask => "Oil flask",
            Self::WaterFlask => "Water flask",
            Self::FrostShard => "Frost shard",
            Self::Lightning => "Lightning",
            Self::Gust => "Gust",
            Self::DoubleCast => "Double cast",
            Self::TripleCast => "Triple cast",
            Self::DamageUp => "Damage up",
            Self::Bounce => "Bounce",
            Self::Pierce => "Pierce",
            Self::Homing => "Homing",
            Self::FireTrail => "Fire trail",
            Self::TriggerSpark => "Trigger spark",
        }
    }

    /// The sort of spell it is, for the player.
    pub fn kind(self) -> &'static str {
        match self {
            Self::Spark
            | Self::Bomb
            | Self::OilFlask
            | Self::WaterFlask
            | Self::FrostShard
            | Self::Lightning
            | Self::Gust => "Projectile",
            Self::DoubleCast | Self::TripleCast => "Multicast",
            Self::DamageUp | Self::Bounce | Self::Pierce | Self::Homing | Self::FireTrail => {
                "Modifier"
            }
            Self::TriggerSpark => "Trigger",
        }
    }

    /// What the spell does, in a few words for the player.
    pub fn description(self) -> &'static str {
        match self {
            Self::Spark => "Fast, cheap, low damage",
            Self::Bomb => "Slow, explodes on hit",
            Self::OilFlask => "Drips oil and bursts into a puddle of it, which burns hot and long",
            Self::WaterFlask => "Bursts into a puddle that puts out fire and slows enemies in it",
            Self::FrostShard => "Weak. Freezes puddles: enemies in them are held, then slide",
            Self::Lightning => "Fast. In water it hurts every enemy in the same puddle",
            Self::Gust => "Blows matter and light enemies away from you, hurts nobody",
            Self::DoubleCast => "Casts the next two spells together",
            Self::TripleCast => "Casts the next three spells together",
            Self::DamageUp => "Next projectile deals double damage",
            Self::Bounce => "Next projectile ricochets twice",
            Self::Pierce => "Next projectile flies through three enemies",
            Self::Homing => "Next projectile turns towards the nearest enemy",
            Self::FireTrail => "Next projectile drops embers on its way",
            Self::TriggerSpark => "On hit, casts the next spell from the impact",
        }
    }

    /// The price in gold.
    pub fn price(self) -> u32 {
        match self {
            Self::Spark => 5,
            Self::Bomb => 12,
            Self::OilFlask => 10,
            Self::WaterFlask => 8,
            Self::FrostShard => 8,
            Self::Lightning => 10,
            Self::Gust => 8,
            Self::DoubleCast => 10,
            Self::TripleCast => 15,
            Self::DamageUp => 8,
            Self::Bounce => 6,
            Self::Pierce => 8,
            Self::Homing => 8,
            Self::FireTrail => 8,
            Self::TriggerSpark => 12,
        }
    }

    /// What its own projectile deals when nothing modifies it, or `None` for a spell
    /// that releases none.
    pub fn damage(self) -> Option<f32> {
        let cast = next_cast(&[Some(self)], 0)?;
        cast.shots.first().map(|shot| shot.damage)
    }

    /// What it adds to the mana cost of the cast it is part of.
    pub fn mana_cost(self) -> f32 {
        match self {
            Self::Spark => 5.0,
            Self::Bomb => 10.0,
            Self::OilFlask => 7.0,
            Self::WaterFlask => 6.0,
            Self::FrostShard => 5.0,
            Self::Lightning => 7.0,
            Self::Gust => 6.0,
            Self::DoubleCast => 2.0,
            Self::TripleCast => 3.0,
            Self::DamageUp => 4.0,
            Self::Bounce => 3.0,
            Self::Pierce => 4.0,
            Self::Homing => 3.0,
            Self::FireTrail => 3.0,
            Self::TriggerSpark => 6.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Liquid {
    Oil,
    Water,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Puddle {
    pub of: Liquid,
    /// How far from where it is spilled it gets.
    pub reach: f32,
}

/// A projectile a cast releases, before it has a place or a direction.
#[derive(Clone, PartialEq, Debug)]
pub struct Shot {
    pub speed: f32,
    pub damage: f32,
    pub radius: f32,
    /// How far around a hit the damage reaches. At zero only the body that was hit
    /// takes it.
    pub blast: f32,
    /// How many enemies it flies through. They are used up before its bounces.
    pub pierces: u32,
    /// How many times it is thrown back by an enemy or a wall it hits.
    pub bounces: u32,
    /// Whether it turns towards the nearest enemy no wall hides from it.
    pub homing: bool,
    /// What it spills around a hit. With oil in it, it also drips on its way.
    pub puddle: Option<Puddle>,
    /// How far around its start it blows matter and light enemies away. Above zero it is a
    /// wind that takes along what it flies over, and only heavy enemies count as hit.
    pub gust: f32,
    /// Whether it turns water to ice, where it starts and on its way.
    pub freezes: bool,
    /// Whether water it meets, or meets a body in, carries its damage to every enemy that stands
    /// there.
    pub shocks: bool,
    /// Whether it drops embers on its way.
    pub leaves_embers: bool,
    /// Released from the place of every hit.
    pub on_hit: Vec<Shot>,
}

const SPARK: Shot = Shot {
    speed: 600.0,
    damage: 10.0,
    radius: 4.0,
    blast: 0.0,
    pierces: 0,
    bounces: 0,
    homing: false,
    puddle: None,
    gust: 0.0,
    freezes: false,
    shocks: false,
    leaves_embers: false,
    on_hit: Vec::new(),
};

const BOMB: Shot = Shot {
    speed: 250.0,
    damage: 25.0,
    radius: 8.0,
    blast: 70.0,
    pierces: 0,
    bounces: 0,
    homing: false,
    puddle: None,
    gust: 0.0,
    freezes: false,
    shocks: false,
    leaves_embers: false,
    on_hit: Vec::new(),
};

const OIL_FLASK: Shot = Shot {
    speed: 400.0,
    damage: 2.0,
    radius: 6.0,
    blast: 0.0,
    pierces: 0,
    bounces: 0,
    homing: false,
    puddle: Some(Puddle {
        of: Liquid::Oil,
        reach: 45.0,
    }),
    gust: 0.0,
    freezes: false,
    shocks: false,
    leaves_embers: false,
    on_hit: Vec::new(),
};

const WATER_FLASK: Shot = Shot {
    speed: 400.0,
    damage: 2.0,
    radius: 6.0,
    blast: 0.0,
    pierces: 0,
    bounces: 0,
    homing: false,
    puddle: Some(Puddle {
        of: Liquid::Water,
        reach: 50.0,
    }),
    gust: 0.0,
    freezes: false,
    shocks: false,
    leaves_embers: false,
    on_hit: Vec::new(),
};

const FROST_SHARD: Shot = Shot {
    speed: 350.0,
    damage: 5.0,
    radius: 4.0,
    blast: 0.0,
    pierces: 0,
    bounces: 0,
    homing: false,
    puddle: None,
    gust: 0.0,
    freezes: true,
    shocks: false,
    leaves_embers: false,
    on_hit: Vec::new(),
};

const LIGHTNING: Shot = Shot {
    speed: 800.0,
    damage: 8.0,
    radius: 4.0,
    blast: 0.0,
    pierces: 0,
    bounces: 0,
    homing: false,
    puddle: None,
    gust: 0.0,
    freezes: false,
    shocks: true,
    leaves_embers: false,
    on_hit: Vec::new(),
};

const GUST: Shot = Shot {
    speed: 450.0,
    damage: 0.0,
    radius: 22.0,
    blast: 0.0,
    pierces: 0,
    bounces: 0,
    homing: false,
    puddle: None,
    gust: 80.0,
    freezes: false,
    shocks: false,
    leaves_embers: false,
    on_hit: Vec::new(),
};

const DAMAGE_UP: f32 = 2.0;
const BOUNCES: u32 = 2;
const PIERCES: u32 = 3;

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
/// asks for casts those there are, and so does a trigger that finds none to release. A
/// modifier with no projectile after it is wasted. `None` if there is no spell at or
/// after `from`.
pub fn next_cast(slots: &[Option<Spell>], from: usize) -> Option<Cast> {
    let mut spells = slots
        .iter()
        .enumerate()
        .skip(from)
        .filter_map(|(slot, spell)| spell.map(|spell| (slot, spell)))
        .peekable();
    spells.peek()?;

    let mut draw = Draw {
        spells: &mut spells,
        mana_cost: 0.0,
        damage_factor: 1.0,
        pierces: 0,
        bounces: 0,
        homing: false,
        leaves_embers: false,
    };
    let shots = draw.shots(1);
    let mana_cost = draw.mana_cost;
    Some(Cast {
        shots,
        mana_cost,
        next: spells.peek().map(|(slot, _)| *slot),
    })
}

struct Draw<'a, I> {
    spells: &'a mut I,
    mana_cost: f32,
    damage_factor: f32,
    pierces: u32,
    bounces: u32,
    homing: bool,
    leaves_embers: bool,
}

impl<I: Iterator<Item = (usize, Spell)>> Draw<'_, I> {
    fn shots(&mut self, mut wanted: usize) -> Vec<Shot> {
        let mut shots = Vec::new();
        while wanted > 0
            && let Some((_, spell)) = self.spells.next()
        {
            wanted -= 1;
            self.mana_cost += spell.mana_cost();
            match spell {
                Spell::Spark => shots.push(self.modified(SPARK)),
                Spell::Bomb => shots.push(self.modified(BOMB)),
                Spell::OilFlask => shots.push(self.modified(OIL_FLASK)),
                Spell::WaterFlask => shots.push(self.modified(WATER_FLASK)),
                Spell::FrostShard => shots.push(self.modified(FROST_SHARD)),
                Spell::Lightning => shots.push(self.modified(LIGHTNING)),
                Spell::Gust => shots.push(self.modified(GUST)),
                Spell::TriggerSpark => {
                    let spark = self.modified(SPARK);
                    shots.push(Shot {
                        on_hit: self.shots(1),
                        ..spark
                    });
                }
                Spell::DoubleCast => wanted += 2,
                Spell::TripleCast => wanted += 3,
                Spell::DamageUp => {
                    self.damage_factor *= DAMAGE_UP;
                    wanted += 1;
                }
                Spell::Bounce => {
                    self.bounces += BOUNCES;
                    wanted += 1;
                }
                Spell::Pierce => {
                    self.pierces += PIERCES;
                    wanted += 1;
                }
                Spell::Homing => {
                    self.homing = true;
                    wanted += 1;
                }
                Spell::FireTrail => {
                    self.leaves_embers = true;
                    wanted += 1;
                }
            }
        }
        shots
    }

    fn modified(&mut self, shot: Shot) -> Shot {
        Shot {
            damage: shot.damage * mem::replace(&mut self.damage_factor, 1.0),
            pierces: shot.pierces + mem::take(&mut self.pierces),
            bounces: shot.bounces + mem::take(&mut self.bounces),
            homing: shot.homing || mem::take(&mut self.homing),
            leaves_embers: shot.leaves_embers || mem::take(&mut self.leaves_embers),
            ..shot
        }
    }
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
    fn triple_cast_casts_the_next_three_together() {
        assert_eq!(
            casts(&[
                Some(TripleCast),
                Some(Spark),
                Some(Spark),
                Some(Spark),
                Some(Spark)
            ]),
            [(3, 18.0), (1, 5.0)]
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
    fn only_spells_with_a_projectile_of_their_own_have_damage() {
        assert_eq!(
            Spell::ALL.map(Spell::damage),
            [
                Some(10.0),
                Some(25.0),
                Some(2.0),
                Some(2.0),
                Some(5.0),
                Some(8.0),
                Some(0.0),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                Some(10.0)
            ]
        );
    }

    fn first_shots(spells: &[Spell]) -> Vec<Shot> {
        let slots: Vec<Option<Spell>> = spells.iter().copied().map(Some).collect();
        next_cast(&slots, 0).unwrap().shots
    }

    #[test]
    fn a_trigger_carries_the_next_spell_and_pays_for_it() {
        assert_eq!(
            next_cast(&[Some(TriggerSpark), None, Some(Bomb), Some(Spark)], 0),
            Some(Cast {
                shots: vec![Shot {
                    on_hit: vec![BOMB],
                    ..SPARK
                }],
                mana_cost: 16.0,
                next: Some(3),
            })
        );
    }

    #[test]
    fn a_trigger_with_nothing_after_it_is_a_spark() {
        assert_eq!(first_shots(&[TriggerSpark]), [SPARK]);
    }

    #[test]
    fn a_trigger_carries_a_whole_multicast() {
        assert_eq!(
            first_shots(&[TriggerSpark, DoubleCast, Bomb, Spark, Spark]),
            [Shot {
                on_hit: vec![BOMB, SPARK],
                ..SPARK
            }]
        );
    }

    #[test]
    fn a_trigger_within_a_multicast_leaves_the_rest_to_the_multicast() {
        assert_eq!(
            first_shots(&[DoubleCast, TriggerSpark, Bomb, Spark]),
            [
                Shot {
                    on_hit: vec![BOMB],
                    ..SPARK
                },
                SPARK
            ]
        );
    }

    #[test]
    fn a_modifier_changes_only_the_next_projectile() {
        let strong = Shot {
            damage: 20.0,
            ..SPARK
        };
        let bouncy = Shot {
            bounces: 2,
            ..SPARK
        };
        assert_eq!(
            first_shots(&[DamageUp, DoubleCast, Spark, Spark]),
            [strong.clone(), SPARK]
        );
        assert_eq!(
            first_shots(&[DoubleCast, Bounce, Spark, Spark]),
            [bouncy, SPARK]
        );
        let piercing = Shot {
            pierces: 3,
            ..SPARK
        };
        let homing = Shot {
            homing: true,
            ..BOMB
        };
        assert_eq!(
            first_shots(&[TripleCast, Pierce, Spark, Homing, Bomb, Spark]),
            [piercing, homing, SPARK]
        );
        let burning = Shot {
            leaves_embers: true,
            ..GUST
        };
        assert_eq!(
            first_shots(&[DoubleCast, FireTrail, Gust, OilFlask]),
            [burning, OIL_FLASK]
        );
        assert_eq!(
            first_shots(&[DamageUp, TriggerSpark, Bomb]),
            [Shot {
                on_hit: vec![BOMB],
                ..strong
            }]
        );
    }

    #[test]
    fn a_modifier_is_cast_together_with_its_projectile() {
        assert_eq!(
            casts(&[Some(DamageUp), Some(Spark), Some(Spark)]),
            [(1, 9.0), (1, 5.0)]
        );
        assert_eq!(casts(&[Some(DamageUp)]), [(0, 4.0)]);
    }

    #[test]
    fn modifiers_add_up() {
        assert_eq!(
            first_shots(&[
                DamageUp, Homing, DamageUp, Bounce, Pierce, Bounce, Pierce, Spark
            ]),
            [Shot {
                damage: 40.0,
                pierces: 6,
                bounces: 4,
                homing: true,
                ..SPARK
            }]
        );
    }

    #[test]
    fn no_spells_make_no_cast() {
        assert_eq!(next_cast(&[], 0), None);
        assert_eq!(next_cast(&[None, None], 0), None);
        assert_eq!(next_cast(&[Some(Spark), None], 1), None);
    }
}
