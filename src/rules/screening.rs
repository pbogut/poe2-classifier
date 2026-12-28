//! Additional checks for otherwise unmatched, verified equipment.
use super::{Decision, Disposal, Equipment, Metric, Slot, Totals, defence_bonuses, disposal};
use crate::config::MagicLimits;
use crate::{Catalogue, Item, Kind, Modifier, Stat};

fn affixes(item: &Item) -> impl Iterator<Item = &Modifier> {
    item.modifiers
        .iter()
        .filter(|m| matches!(m.kind, Kind::Prefix | Kind::Suffix))
}

fn within(stat: &Stat, cap: u16) -> bool {
    stat.valid_disposal_rolls()
        && stat
            .rolls
            .iter()
            .all(|v| (0.0..=f64::from(cap)).contains(&v.value))
}

fn magic_utility(stat: &Stat, slot: Slot, r: &Disposal, s: &MagicLimits) -> bool {
    let cap = match stat.template.as_str() {
        "#% increased Projectile Speed" if slot == Slot::Quiver => s.max_projectile_speed,
        "#% increased Critical Hit Chance for Attacks" if slot == Slot::Quiver => {
            s.max_quiver_critical_chance
        }
        "# to Dexterity" if slot == Slot::Quiver => s.max_support_attribute.min(20),
        "Gain # Mana per enemy killed" if slot == Slot::Quiver => 20,
        _ if slot == Slot::Quiver => return false,
        "# to Strength" | "# to Intelligence" | "# to Dexterity" => s.max_support_attribute,
        "# to maximum Mana" => s.max_support_mana,
        "# to maximum Life" => r.max_life,
        "# to maximum Energy Shield" => r.max_flat_defence,
        "#% increased Evasion Rating" => r.max_defence_percent,
        "# to Stun Threshold" => s.max_stun_threshold,
        "#% increased Mana Regeneration Rate" => 30,
        "#% increased Critical Damage Bonus" if slot == Slot::Amulet => s.max_critical_damage,
        _ => return false,
    };
    within(stat, cap)
}

fn magic(
    item: &Item,
    gear: &Equipment,
    t: &Totals,
    r: &Disposal,
    s: &MagicLimits,
) -> Option<Decision> {
    let base = Catalogue::bundled().base(item)?;
    // Implicits already matched the catalogue. Exclude effects with independent
    // crafting value, such as extra skill slots or additional projectiles.
    if !base.implicits.iter().all(|id| {
        matches!(
            id.as_str(),
            "QuiverImplicitIncreasedAccuracy1"
                | "QuiverImplicitLifeGainPerTarget1"
                | "QuiverImplicitArrowSpeed1"
                | "QuiverImplicitStunThresholdReduction1"
                | "RingImplicitChaosResistance1"
                | "RingImplicitIncreasedCastSpeed1"
                | "RingImplicitIncreasedMana1"
                | "RingImplicitIncreasedAccuracy1"
                | "AmuletImplicitManaRegeneration1"
                | "AmuletImplicitBaseSpirit1"
                | "AmuletImplicitStrength1"
                | "AmuletImplicitDexterity1"
                | "AmuletImplicitIntelligence1"
                | "BodyArmourImplicitGloryOnWarcry1"
                | "BodyArmourImplicitSlowPotency1"
        )
    }) {
        return None;
    }
    let rule = match gear.slot {
        Slot::Quiver if item.quality.is_none() && item.sockets.is_none() => "quiver.utility",
        Slot::Ring | Slot::Amulet => "jewellery.utility",
        slot if slot.armour() => {
            let (flat, percent) = defence_bonuses(item)?;
            if flat > r.max_flat_defence.into() || percent > r.max_defence_percent.into() {
                return None;
            }
            "armour.utility"
        }
        _ => return None,
    };
    if t.get(Metric::Mana) > s.max_support_mana.into()
        || [Metric::Strength, Metric::Dexterity, Metric::Intelligence]
            .iter()
            .any(|&key| t.get(key) > s.max_support_attribute.into())
        || !affixes(item).all(|m| {
            m.tier.is_some_and(|tier| tier > 1)
                && m.stats
                    .iter()
                    .all(|stat| magic_utility(stat, gear.slot, r, s))
        })
    {
        return None;
    }
    let rolls = affixes(item)
        .flat_map(|m| &m.stats)
        .map(Stat::describe)
        .collect::<Vec<_>>()
        .join(", ");
    Some(disposal(
        item,
        gear,
        r,
        rule,
        format!("Only minor explicit rolls: {rolls}"),
    ))
}

pub(super) fn weak(item: &Item, gear: &Equipment, t: &Totals, r: &Disposal) -> Option<Decision> {
    let s = r.screening_for(item)?;
    if !r.allow_utility_rolls || !r.allow_moderate_secondary {
        return None;
    }
    if item.rarity == "Magic" {
        return magic(item, gear, t, r, s.magic.as_ref()?);
    }
    None
}
