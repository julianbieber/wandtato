//! What gold can improve about the player's body, and by how much.

use super::{combat::Health, player::Stats};

/// Something that makes the player stronger for the rest of the run. The same item
/// adds up when applied again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    Heart,
    Boots,
    Magnet,
}

impl Item {
    pub const ALL: [Self; 3] = [Self::Heart, Self::Boots, Self::Magnet];

    pub fn name(self) -> &'static str {
        match self {
            Self::Heart => "Heart",
            Self::Boots => "Boots",
            Self::Magnet => "Magnet",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Heart => "20 more maximum health",
            Self::Boots => "10 % more of the base speed",
            Self::Magnet => "Picks up gold from 30 further away",
        }
    }

    /// The price in gold.
    pub fn price(self) -> u32 {
        match self {
            Self::Heart => 12,
            Self::Boots => 12,
            Self::Magnet => 8,
        }
    }

    /// Improves the body at once. More maximum health also heals by as much.
    pub fn apply(self, health: &mut Health, stats: &mut Stats) {
        match self {
            Self::Heart => {
                health.max += 20.0;
                health.current += 20.0;
            }
            Self::Boots => stats.speed += 0.1 * Stats::default().speed,
            Self::Magnet => stats.reach += 30.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(items: &[Item]) -> (Health, Stats) {
        let (mut health, mut stats) = (Health::full(100.0), Stats::default());
        for item in items {
            item.apply(&mut health, &mut stats);
        }
        (health, stats)
    }

    #[test]
    fn hearts_add_up_and_fill_the_health_they_add() {
        let (health, stats) = after(&[Item::Heart, Item::Heart]);
        assert_eq!(health, Health::full(140.0));
        assert_eq!(stats, Stats::default());
    }

    #[test]
    fn every_pair_of_boots_adds_a_tenth_of_the_base_speed() {
        let (health, stats) = after(&[Item::Boots, Item::Boots]);
        let base = Stats::default();
        assert!((stats.speed - 1.2 * base.speed).abs() < 0.01);
        assert_eq!(stats.reach, base.reach);
        assert_eq!(health, Health::full(100.0));
    }

    #[test]
    fn every_magnet_adds_the_same_reach() {
        let (health, stats) = after(&[Item::Magnet, Item::Magnet]);
        let base = Stats::default();
        assert_eq!(stats.reach, base.reach + 60.0);
        assert_eq!(stats.speed, base.speed);
        assert_eq!(health, Health::full(100.0));
    }
}
