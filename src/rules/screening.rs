//! Additional checks for otherwise unmatched, verified equipment.
use super::{Decision, Disposal, Equipment, Metric, Slot, Totals, defence_bonuses, disposal};
use crate::config::{AttackScreen, MagicLimits, RareLimits};
use crate::equipment::{base_dps, consistent_attack};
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
            let bonuses = defence_bonuses(item)?;
            if bonuses.flat > r.max_flat_defence.into()
                || bonuses.percent > r.max_defence_percent.into()
            {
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

fn attack(
    item: &Item,
    gear: &Equipment,
    t: &Totals,
    r: &Disposal,
    s: &AttackScreen,
) -> Option<Decision> {
    r.attack.as_ref()?;
    let base = Catalogue::bundled().base(item)?;
    if gear.slot == Slot::Crossbow && item.reload_hundredths.is_none()
        || base.implicits.iter().any(|id| {
            matches!(
                id.as_str(),
                "BowImplicitMarkLimit1"
                    | "QuarterstaffImplicitCurseLimit1"
                    | "CrossbowImplicitMergingDoubleProjectiles1"
            )
        })
    {
        return None;
    }
    let base_dps = base_dps(base)?;
    let class_limit = super::attack_limit(item, gear.slot, r)?;
    let ceiling = (base_dps * f64::from(s.max_base_dps_percent))
        .min(f64::from(class_limit) * f64::from(s.max_class_limit_percent))
        / 100.;
    let dps = item.dps()?;
    let physical = t.get(Metric::PhysicalPercent);
    if dps > ceiling || physical > 100. || !consistent_attack(item) {
        return None;
    }

    // Keep stacked damage prefixes, fast weapons, exceptional single rolls,
    // and effects such as elemental scaling that raw DPS doesn't capture.
    let mut added_hit = false;
    let mut good_rolls = 0;
    let mut used_secondary = false;
    for block in affixes(item) {
        let tier = block.tier?;
        let mut offensive = false;
        let mut secondary = false;
        for stat in &block.stats {
            match stat.template.as_str() {
                "Adds # to # Physical Damage" if physical > 0. => return None,
                "Adds # to # Physical Damage"
                | "Adds # to # Fire Damage"
                | "Adds # to # Cold Damage"
                | "Adds # to # Lightning Damage" => {
                    if added_hit || !stat.valid_disposal_rolls() {
                        return None;
                    }
                    added_hit = true;
                    offensive = true;
                }
                "#% increased Physical Damage" if within(stat, 100) => offensive = true,
                "#% increased Critical Hit Chance"
                    if within(stat, s.max_local_critical_percent) =>
                {
                    offensive = true
                }
                "#% increased Critical Hit Chance"
                | "#% increased Attack Speed"
                | "#% increased Elemental Damage with Attacks"
                | "#% to Critical Damage Bonus" => return None,
                "# to Accuracy Rating" if within(stat, 60) => (),
                "Grants # Life per Enemy Hit" if within(stat, 5) => (),
                "Causes #% increased Stun Buildup" if tier >= 3 && within(stat, 60) => (),
                _ => match super::strength(stat, tier, gear.slot, r, false) {
                    super::Strength::Weak => (),
                    super::Strength::Secondary => secondary = true,
                    super::Strength::Protected => return None,
                },
            }
        }
        if secondary && used_secondary {
            return None;
        }
        used_secondary |= secondary;
        if offensive && tier <= 3 {
            good_rolls += 1;
            if tier <= 2 || good_rolls > 1 {
                return None;
            }
        }
    }
    Some(disposal(
        item,
        gear,
        r,
        "weapon.relative_dps",
        format!(
            "{dps:.2} raw DPS vs {base_dps:.2} base, no speed or exceptional damage, {} open prefixes, {} open suffixes",
            gear.open_prefixes, gear.open_suffixes
        ),
    ))
}

fn rare_armour(
    item: &Item,
    gear: &Equipment,
    t: &Totals,
    r: &Disposal,
    s: &RareLimits,
) -> Option<Decision> {
    use Metric::{ElementalResistance, Life, Mana};
    let base = Catalogue::bundled().base(item)?;
    if !base.implicits.is_empty()
        || !base.tags.iter().any(|tag| tag == "armour")
        || gear.open_prefixes > 0 && gear.open_suffixes > 0
        || t.get(Life) > r.max_life.into()
        || t.get(Mana) > r.max_mana.into()
        || t.get(ElementalResistance) > r.max_elemental_resistance.into()
    {
        return None;
    }
    let mut used_secondary = false;
    for block in affixes(item) {
        let tier = block.tier?;
        if tier == 1 || tier == 2 && gear.open_prefixes > 0 {
            return None;
        }
        let mut secondary = false;
        for stat in &block.stats {
            if !stat.valid_disposal_rolls() {
                return None;
            }
            match stat.template.as_str() {
                "# to maximum Life"
                | "# to maximum Mana"
                | "#% to Fire Resistance"
                | "#% to Cold Resistance"
                | "#% to Lightning Resistance"
                | "# to Armour"
                | "# to Evasion Rating"
                | "# to maximum Energy Shield" => (),
                template if !super::increased_defences(template).is_empty() => (),
                "# to Accuracy Rating"
                | "# to Stun Threshold"
                | "#% increased Energy Shield Recharge Rate"
                | "#% reduced Attribute Requirements"
                | "#% reduced Chill Duration on you"
                | "#% reduced Freeze Duration on you"
                | "#% reduced Shock duration on you"
                | "#% reduced Ignite Duration on you"
                | "#% reduced Poison Duration on you"
                | "#% reduced Duration of Bleeding on You" => {
                    match super::strength(stat, tier, gear.slot, r, false) {
                        super::Strength::Weak => (),
                        super::Strength::Secondary => secondary = true,
                        super::Strength::Protected => return None,
                    }
                }
                _ => return None,
            }
        }
        if used_secondary && secondary {
            return None;
        }
        used_secondary |= secondary;
    }
    let bonuses = defence_bonuses(item)?;
    if bonuses.flat > r.max_flat_defence.into()
        || bonuses.percent_of_base > s.max_base_defence_percent.into()
    {
        return None;
    }
    Some(disposal(
        item,
        gear,
        r,
        "armour.relative_defence",
        format!(
            "Defences at most {}% of base, {}",
            bonuses.percent_of_base,
            t.describe([Life, Mana, ElementalResistance])
        ),
    ))
}

fn rare_caster(
    item: &Item,
    gear: &Equipment,
    t: &Totals,
    r: &Disposal,
    s: &RareLimits,
) -> Option<Decision> {
    use Metric::{Mana, MoreSpellDamage};
    let skill = super::weak_caster(item, t, r.caster.as_ref()?)?;
    let damage = t.get(MoreSpellDamage);
    if damage > s.max_more_spell_percent.into() || t.get(Mana) > s.max_caster_mana.into() {
        return None;
    }
    let mut used_secondary = false;
    for block in affixes(item) {
        let tier = block.tier?;
        let mut secondary = false;
        for stat in &block.stats {
            let cap = match stat.template.as_str() {
                "#% increased Exposure Effect" if damage == 0. && tier >= 2 => {
                    s.max_exposure_percent
                }
                _ if tier < 3 => return None,
                "#% more Spell Damage" => s.max_more_spell_percent,
                "# to maximum Mana" => s.max_caster_mana,
                "#% increased Mana Regeneration Rate" => {
                    // This check allows larger regeneration rolls, but they still
                    // use the same secondary allowance as a moderate attribute.
                    secondary |=
                        super::strength(stat, tier, gear.slot, r, false) != super::Strength::Weak;
                    s.max_mana_regeneration_percent
                }
                "# to Intelligence" | "# to Strength" | "# to Dexterity" => {
                    match super::strength(stat, tier, gear.slot, r, false) {
                        super::Strength::Weak => (),
                        super::Strength::Secondary => secondary = true,
                        super::Strength::Protected => return None,
                    }
                    r.max_attribute
                }
                "#% reduced Attribute Requirements" => 35,
                _ => return None,
            };
            if !within(stat, cap) {
                return None;
            }
        }
        if used_secondary && secondary {
            return None;
        }
        used_secondary |= secondary;
    }
    Some(disposal(
        item,
        gear,
        r,
        "caster.utility",
        format!("{skill}, {}", t.describe([MoreSpellDamage, Mana])),
    ))
}

pub(super) fn weak(item: &Item, gear: &Equipment, t: &Totals, r: &Disposal) -> Option<Decision> {
    let s = r.screening_for(item)?;
    if !matches!(item.rarity.as_str(), "Magic" | "Rare")
        || !r.allow_utility_rolls
        || !r.allow_moderate_secondary
        || item.rarity == "Rare" && gear.open_prefixes + gear.open_suffixes > 2
    {
        return None;
    }
    if gear.slot.attack_weapon() {
        if gear.open_prefixes > 0 && gear.open_suffixes > 0 {
            return None;
        }
        return attack(item, gear, t, r, s.attack.as_ref()?);
    }
    if item.rarity == "Magic" {
        return magic(item, gear, t, r, s.magic.as_ref()?);
    }
    let limits = s.rare.as_ref()?;
    match gear.slot {
        Slot::Caster => rare_caster(item, gear, t, r, limits),
        slot if slot.armour() => rare_armour(item, gear, t, r, limits),
        _ => None,
    }
}
