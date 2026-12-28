//! Ordinary, verified gear needs a positive reason to keep it.
use super::{Decision, Disposal, Equipment, Metric, Slot, Totals, disposal};
use crate::{Item, Kind, Stat};

fn added_attack(stat: &Stat) -> bool {
    stat.template.starts_with("Adds # to # ") && stat.template.ends_with(" to Attacks")
}

pub(super) fn desirable(slot: Slot, stat: &Stat) -> bool {
    let s = stat.template.as_str();
    if slot.attack_weapon() {
        return (s.starts_with("Adds # to # ") && s.ends_with(" Damage"))
            || matches!(
                s,
                "#% increased Physical Damage"
                    | "#% increased Elemental Damage with Attacks"
                    | "#% increased Attack Speed"
                    | "#% increased Critical Hit Chance"
                    | "#% to Critical Damage Bonus"
            );
    }
    if matches!(slot, Slot::Caster | Slot::Focus)
        && matches!(
            s,
            "#% increased Spell Damage"
                | "#% more Spell Damage"
                | "#% increased Cast Speed"
                | "#% increased Critical Hit Chance for Spells"
                | "#% increased Critical Spell Damage Bonus"
                | "#% increased Spirit"
                | "Allies in your Presence have #% increased Critical Hit Chance"
                | "Allies in your Presence have #% increased Critical Damage Bonus"
        )
    {
        return true;
    }
    if matches!(
        slot,
        Slot::Gloves | Slot::Quiver | Slot::Ring | Slot::Amulet
    ) && (added_attack(stat)
        || matches!(
            s,
            "#% increased Attack Speed"
                | "#% increased Damage with Bow Skills"
                | "#% increased Critical Hit Chance for Attacks"
                | "#% increased Critical Damage Bonus for Attack Damage"
                | "#% increased Critical Hit Chance"
                | "#% increased Critical Damage Bonus"
                | "#% increased Spell Damage"
                | "#% increased Cast Speed"
        ))
    {
        return true;
    }
    matches!(
        s,
        "# to maximum Life"
            | "#% to Fire Resistance"
            | "#% to Lightning Resistance"
            | "#% to Cold Resistance"
            | "#% to Chaos Resistance"
            | "#% to all Elemental Resistances"
            | "#% increased Movement Speed"
            | "# to Spirit"
            | "# to maximum Energy Shield"
            | "# to Armour"
            | "# to Evasion Rating"
    ) || !crate::equipment::increased_defences(s).is_empty()
}

fn combination(item: &Item, gear: &Equipment, t: &Totals) -> Option<Decision> {
    use Metric::*;
    let slot = gear.slot;
    let life = t.get(Life);
    let resistance = t.get(ElementalResistance);
    if life >= 90. && resistance >= 40.
        || resistance >= 75.
        || t.get(ChaosResistance) >= 25. && (life >= 70. || resistance >= 35.)
    {
        return Some(Decision::review(
            "defence.combination",
            t.describe([Life, ElementalResistance, ChaosResistance]),
        ));
    }
    if slot.attack_weapon() {
        let dps = item.dps()?;
        let threshold = if item.class.starts_with("Two Hand ")
            || matches!(slot, Slot::Quarterstaff | Slot::Talisman | Slot::Crossbow)
        {
            300.
        } else {
            220.
        };
        let crit = item.critical_chance?;
        if dps >= threshold
            || t.get(AttackSpeed) >= 15. && (crit >= 20. || dps >= 160. && crit >= 15.)
        {
            return Some(Decision::review(
                "weapon.performance",
                format!(
                    "{dps:.2} raw DPS, {crit}% critical chance, {}",
                    t.describe([AttackSpeed])
                ),
            ));
        }
    }
    if matches!(slot, Slot::Caster | Slot::Focus)
        && t.get(CastSpeed) >= 15.
        && (t.get(MoreSpellDamage) >= 30. || t.get(SpellDamage) >= 60.)
    {
        return Some(Decision::review(
            "caster.combination",
            t.describe([SpellDamage, MoreSpellDamage, CastSpeed]),
        ));
    }
    let stats = item.modifiers.iter().flat_map(|m| &m.stats);
    for stat in stats.clone() {
        if stat.template.starts_with("# to Level of ")
            && stat.template.ends_with(" Skills")
            && let Some(levels) = stat.rolls.first()
            && (levels.value >= 4.
                || !slot.attack_weapon() && (levels.value >= 2. || slot == Slot::Quiver)
                || levels.value >= 2. && t.get(Dps) >= 170.)
        {
            return Some(Decision::review("general.skills", stat.describe()));
        }
    }
    let amount = |template: &str| {
        stats
            .clone()
            .filter(|s| s.template == template)
            .map(|s| s.rolls[0].value)
            .sum::<f64>()
    };
    let spirit = amount("# to Spirit");
    let conversion = amount("#% of Armour also applies to Elemental Damage");
    if conversion >= 35. && life >= 100. {
        return Some(Decision::review(
            "armour.elemental",
            format!("{conversion}% of armour applies to elemental damage, {life} life"),
        ));
    }
    if amount("Grants # additional Skill Slot") > 0. && (life >= 80. || resistance >= 30.) {
        return Some(Decision::review(
            "general.skill_slot",
            format!(
                "Additional skill slot, {}",
                t.describe([Life, ElementalResistance])
            ),
        ));
    }
    let es = item
        .defences
        .get("Energy Shield")
        .copied()
        .unwrap_or_default();
    if spirit >= 40. && (es >= 200 || t.get(CastSpeed) >= 15. || life >= 80.) {
        return Some(Decision::review(
            "spirit.combination",
            format!(
                "{spirit} Spirit, {es} energy shield, {}",
                t.describe([CastSpeed, Life])
            ),
        ));
    }
    if matches!(slot, Slot::Ring | Slot::Amulet)
        && resistance >= 45.
        && (life >= 60. || amount("# to Accuracy Rating") >= 350.)
    {
        return Some(Decision::review(
            "jewellery.combination",
            format!(
                "{}, {} accuracy",
                t.describe([Life, ElementalResistance]),
                amount("# to Accuracy Rating")
            ),
        ));
    }
    if matches!(
        slot,
        Slot::Quiver | Slot::Gloves | Slot::Ring | Slot::Amulet
    ) {
        let strong = |template: &str, max_tier| {
            item.modifiers.iter().any(|m| {
                m.tier.is_some_and(|tier| tier <= max_tier)
                    && m.stats.iter().any(|s| s.template == template)
            })
        };
        let rarity = "#% increased Rarity of Items found";
        if strong(rarity, 1)
            && strong("#% increased Attack Speed", 2)
            && let Some(hit) = stats.clone().find(|s| added_attack(s))
        {
            return Some(Decision::review(
                "attack.combination",
                format!(
                    "{}% item rarity, {}, {}",
                    amount(rarity),
                    t.describe([AttackSpeed]),
                    hit.describe()
                ),
            ));
        }
        for m in &item.modifiers {
            if matches!(m.kind, Kind::Prefix | Kind::Suffix)
                && let Some(tier) = m.tier
                && let Some(stat) = m.stats.iter().find(|s| added_attack(s))
                && (tier == 1
                    || tier == 2 && life >= 70.
                    || t.get(AttackSpeed) >= 14.
                        && stat.rolls.iter().map(|r| r.value).sum::<f64>() >= 30.)
            {
                return Some(Decision::review(
                    "attack.combination",
                    format!(
                        "T{tier} {}, {}",
                        stat.describe(),
                        t.describe([AttackSpeed, Life])
                    ),
                ));
            }
        }
    }
    None
}

pub(super) fn decide(item: &Item, gear: &Equipment, t: &Totals, r: &Disposal) -> Decision {
    if let Some(review) = combination(item, gear, t) {
        return review;
    }
    if let Some(charm) = &gear.charm {
        let Some(limit) = r.max_charm_duration_percent else {
            return Decision::review("protected.charm", "Rules protect all charms");
        };
        let reason = format!(
            "{:.1}s, {}% increased duration, {} uses per refill (base {}), {} Guard",
            charm.seconds, charm.duration_percent, charm.uses, charm.base_uses, charm.guard
        );
        if charm.uses > charm.base_uses
            || charm.guard >= 205
            || charm.duration_percent > u32::from(limit)
        {
            return Decision::review("charm.performance", reason);
        }
        return disposal(item, gear, r, "charm.weak", reason);
    }
    if gear.defence_percent.is_some_and(|percent| percent >= 250)
        && item
            .defences
            .iter()
            .any(|(name, &rating)| rating >= if name == "Energy Shield" { 180 } else { 700 })
    {
        let ratings = item
            .defences
            .iter()
            .map(|(name, value)| format!("{value} {name}"))
            .collect::<Vec<_>>()
            .join(", ");
        return Decision::review("defence.performance", ratings);
    }
    let reason = match item.dps() {
        Some(dps) => format!("{dps:.2} raw DPS, no strong offensive combination"),
        None => format!(
            "No upgrade, crafting or combination rule matched. {}",
            t.describe([Metric::Life, Metric::ElementalResistance])
        ),
    };
    disposal(item, gear, r, "value.low", reason)
}
