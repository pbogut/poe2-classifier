use crate::config::{Boots, Disposal, General, Metric, Preference};
use crate::equipment::{Equipment, Slot};
use crate::{Action, Item, Kind, Profile, Rules, Stat};
use std::collections::BTreeMap;

pub(crate) struct Decision {
    pub action: Action,
    pub rule: &'static str,
    pub reasons: Vec<String>,
}

impl Decision {
    pub fn review(rule: &'static str, reason: impl Into<String>) -> Self {
        Self {
            action: Action::Review,
            rule,
            reasons: vec![reason.into()],
        }
    }
}

impl Metric {
    fn label(self) -> &'static str {
        match self {
            Self::Life => "life",
            Self::Mana => "mana",
            Self::FireResistance => "% fire resistance",
            Self::LightningResistance => "% lightning resistance",
            Self::ColdResistance => "% cold resistance",
            Self::ChaosResistance => "% chaos resistance",
            Self::ElementalResistance => "% combined elemental resistance",
            Self::MovementSpeed => "% movement speed",
            Self::Evasion => "evasion",
            Self::EvasionPercent => "% increased evasion",
            Self::AttackSpeed => "% attack speed",
            Self::Dps => "raw DPS",
            Self::Strength => "strength",
            Self::Dexterity => "dexterity",
            Self::Intelligence => "intelligence",
            Self::SpellDamage => "% spell damage",
            Self::MoreSpellDamage => "% more spell damage",
            Self::CastSpeed => "% cast speed",
            Self::PhysicalPercent => "% physical damage",
        }
    }
}

#[derive(Default)]
struct Totals(BTreeMap<Metric, f64>);

impl Totals {
    fn get(&self, key: Metric) -> f64 {
        self.0.get(&key).copied().unwrap_or_default()
    }

    fn describe(&self, keys: impl IntoIterator<Item = Metric>) -> String {
        keys.into_iter()
            .map(|k| {
                let space = if k.label().starts_with('%') { "" } else { " " };
                format!("{}{space}{}", self.get(k), k.label())
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn from_item(item: &Item) -> Self {
        use Metric::*;
        let mut totals = Self::default();
        for stat in item.modifiers.iter().flat_map(|m| &m.stats) {
            let Some(roll) = stat.rolls.first() else {
                continue;
            };
            let key = match stat.template.as_str() {
                "# to maximum Life" => Life,
                "# to maximum Mana" => Mana,
                "#% to Fire Resistance" => FireResistance,
                "#% to Cold Resistance" => ColdResistance,
                "#% to Lightning Resistance" => LightningResistance,
                "#% to Chaos Resistance" => ChaosResistance,
                "#% to all Elemental Resistances" => {
                    for key in [FireResistance, ColdResistance, LightningResistance] {
                        *totals.0.entry(key).or_default() += roll.value;
                    }
                    continue;
                }
                "#% increased Movement Speed" => MovementSpeed,
                "#% increased Evasion Rating" => EvasionPercent,
                "#% increased Attack Speed" => AttackSpeed,
                "# to Strength" => Strength,
                "# to Dexterity" => Dexterity,
                "# to Intelligence" => Intelligence,
                "#% increased Spell Damage" => SpellDamage,
                "#% more Spell Damage" => MoreSpellDamage,
                "#% increased Cast Speed" => CastSpeed,
                "#% increased Physical Damage" => PhysicalPercent,
                _ => continue,
            };
            *totals.0.entry(key).or_default() += roll.value;
        }
        let resistance = totals.get(FireResistance)
            + totals.get(ColdResistance)
            + totals.get(LightningResistance);
        totals.0.insert(ElementalResistance, resistance);
        if let Some(&evasion) = item.defences.get("Evasion Rating") {
            totals.0.insert(Evasion, f64::from(evasion));
        }
        if let Some(dps) = item.dps() {
            totals.0.insert(Dps, dps);
        }
        totals
    }
}

fn boots(t: &Totals, gear: &Equipment, r: &Boots) -> Option<Decision> {
    use Metric::*;
    let speed = t.get(MovementSpeed);
    let life = t.get(Life);
    let res = t.get(ElementalResistance);
    if speed >= r.speed.into() {
        Some(Decision::review("boots.speed", t.describe([MovementSpeed])))
    } else if speed >= r.combined_speed.into()
        && (life >= r.combined_life.into() || res >= r.combined_resistance.into())
    {
        Some(Decision::review(
            "boots.combination",
            t.describe([MovementSpeed, Life, ElementalResistance]),
        ))
    } else if life >= r.high_life.into() && res >= r.high_resistance.into() {
        Some(Decision::review(
            "boots.life_resistance",
            t.describe([Life, ElementalResistance]),
        ))
    } else if speed == 0. && res >= r.open_prefix_resistance.into() && gear.open_prefixes > 0 {
        Some(Decision::review(
            "boots.open_prefix",
            format!(
                "{} and a free prefix for movement speed",
                t.describe([ElementalResistance])
            ),
        ))
    } else {
        None
    }
}

fn desirable(slot: Slot, stat: &Stat) -> bool {
    let s = stat.template.as_str();
    if slot == Slot::Caster {
        return s.contains("Spell") || s.contains("Cast Speed") || s.contains("Critical");
    }
    if slot.attack_weapon() {
        return s.contains("Damage") || s.contains("Attack Speed") || s.contains("Critical");
    }
    if matches!(
        slot,
        Slot::Gloves | Slot::Quiver | Slot::Ring | Slot::Amulet
    ) && (s.contains("to Attacks") || s.contains("Attack Speed") || s.contains("Critical"))
    {
        return true;
    }
    s.ends_with("maximum Life")
        || s.contains("Resistance")
        || s.contains("Movement Speed")
        || s.contains("Evasion")
        || s.contains("Energy Shield")
        || s.contains("Armour")
        || s.contains("Spirit")
}

fn general(item: &Item, gear: &Equipment, t: &Totals, r: &General) -> Option<Decision> {
    let mut tiers = item
        .modifiers
        .iter()
        .filter(|m| {
            matches!(m.kind, Kind::Prefix | Kind::Suffix)
                && m.stats.iter().any(|s| desirable(gear.slot, s))
        })
        .filter_map(|m| m.tier)
        .collect::<Vec<_>>();
    tiers.sort_unstable();
    if tiers.get(1).is_some_and(|&n| n <= r.pair_tier)
        || tiers.get(2).is_some_and(|&n| n <= r.triple_tier)
    {
        let count = tiers.iter().filter(|&&tier| tier <= r.triple_tier).count();
        return Some(Decision::review(
            "general.combination",
            format!(
                "{count} desirable T1-T{} affixes for {}",
                r.triple_tier, item.class
            ),
        ));
    }
    use Metric::*;
    for (key, minimum, free) in [
        (Life, r.exceptional_life, gear.open_suffixes),
        (FireResistance, r.exceptional_resistance, gear.open_prefixes),
        (
            LightningResistance,
            r.exceptional_resistance,
            gear.open_prefixes,
        ),
        (ColdResistance, r.exceptional_resistance, gear.open_prefixes),
        (
            PhysicalPercent,
            r.exceptional_physical_percent,
            gear.open_prefixes,
        ),
        (SpellDamage, r.exceptional_spell_percent, gear.open_suffixes),
        (
            MoreSpellDamage,
            r.exceptional_more_spell_percent,
            gear.open_suffixes,
        ),
    ] {
        if free > 0 && t.get(key) >= minimum.into() {
            return Some(Decision::review(
                "general.craft",
                format!("{} with room for another useful affix", t.describe([key])),
            ));
        }
    }
    None
}

fn weak(stat: &Stat, r: &Disposal) -> bool {
    let cap = match stat.template.as_str() {
        "# to maximum Life" => r.max_life,
        "# to maximum Mana" => r.max_mana,
        "# to Strength" | "# to Intelligence" | "# to Dexterity" => r.max_attribute,
        "# to Evasion Rating" | "# to Armour" | "# to maximum Energy Shield" => r.max_flat_defence,
        "#% increased Evasion Rating" | "#% increased Armour" | "#% increased Energy Shield" => {
            r.max_defence_percent
        }
        "#% to Fire Resistance" | "#% to Cold Resistance" | "#% to Lightning Resistance" => {
            r.max_elemental_resistance
        }
        "Adds # to # Physical Damage"
        | "Adds # to # Cold Damage"
        | "Adds # to # Lightning Damage"
        | "Adds # to # Fire Damage" => r.max_added_hit,
        "#% increased Attack Speed" => r.max_attack_speed,
        _ => return false,
    };
    stat.rolls
        .iter()
        .all(|v| v.value >= 0.0 && v.value <= cap.into())
}

fn low_value(item: &Item, gear: &Equipment, t: &Totals, r: &Disposal) -> Option<Decision> {
    use Metric::*;
    let magic = item.rarity == "Magic";
    if (magic && gear.open_prefixes + gear.open_suffixes != 0)
        || (!magic && gear.open_prefixes + gear.open_suffixes > 2)
        || t.get(Life) > r.max_life.into()
        || t.get(Mana) > r.max_mana.into()
        || t.get(ElementalResistance) > r.max_elemental_resistance.into()
    {
        return None;
    }
    let base = item.base.as_deref()?;
    for block in item
        .modifiers
        .iter()
        .filter(|m| matches!(m.kind, Kind::Prefix | Kind::Suffix))
    {
        // A full magic Greatbow can have excellent speed but very little damage.
        let speed_exception = magic
            && base == "Greatbow"
            && block.kind == Kind::Suffix
            && block.stats.len() == 1
            && block.stats[0].template == "#% increased Attack Speed";
        if (!speed_exception && block.tier? <= 3) || block.stats.iter().any(|s| !weak(s, r)) {
            return None;
        }
    }
    if gear.slot.attack_weapon() && !crate::equipment::consistent_attack(item) {
        return Some(Decision::review(
            "protected.damage",
            "Displayed damage or speed does not match local rolls",
        ));
    }
    if matches!(
        gear.slot,
        Slot::Body | Slot::Gloves | Slot::Helmet | Slot::Boots
    ) && !crate::equipment::consistent_defences(item)
    {
        return Some(Decision::review(
            "protected.properties",
            "Missing or inconsistent displayed defences",
        ));
    }
    let (rule, reason) = match base {
        "Greatbow" | "Zealot Bow" | "Militant Bow" | "Recurve Bow" | "Torment Club"
        | "Greatmace" | "Giant Maul"
            if gear.slot.attack_weapon() && item.dps()? <= r.max_attack_dps.into() =>
        {
            (
                "weapon.low_dps",
                format!(
                    "{:.2} raw DPS, weak damage rolls, {} open prefixes",
                    item.dps()?,
                    gear.open_prefixes
                ),
            )
        }
        "Leatherplate Boots" | "Lizardscale Boots" | "Flared Boots" | "Rawhide Boots"
        | "Stone Greaves" | "Reefsteel Greaves" | "Hardened Bracers" | "Engraved Bracers"
        | "Titan Mitts" | "Embroidered Gloves" | "Hunter Hood" | "Leatherbound Hood"
        | "Velvet Cap" | "Fierce Greathelm" | "Jade Tiara" | "Smuggler Coat" | "Mystic Raiment"
        | "Chieftain Cuirass" | "Ancestral Mail" => (
            "armour.weak",
            format!(
                "Only low rolls, {}",
                t.describe([Life, ElementalResistance])
            ),
        ),
        "Ruby Ring" | "Sapphire Ring" | "Topaz Ring" | "Lazuli Ring" | "Emerald Ring"
        | "Amber Amulet" | "Jade Amulet" | "Lapis Amulet" => (
            "jewellery.weak",
            format!(
                "Only low rolls, {}",
                t.describe([Life, ElementalResistance])
            ),
        ),
        _ => return None,
    };
    let mut reasons = vec![reason];
    let action = if r.prefer_salvage
        && (item.quality.unwrap_or(0) > 0 || item.sockets.unwrap_or(0) > 0)
        && !matches!(gear.slot, Slot::Ring | Slot::Amulet)
    {
        reasons.push(format!(
            "{} sockets, {}% quality",
            item.sockets.unwrap_or(0),
            item.quality.unwrap_or(0)
        ));
        Action::Salvage
    } else {
        match if magic { r.magic } else { r.rare } {
            Preference::Vendor => Action::Vendor,
            Preference::Disenchant => Action::Disenchant,
        }
    };
    Some(Decision {
        action,
        rule,
        reasons,
    })
}

pub(crate) fn decide(item: &Item, gear: &Equipment, rules: &Rules, profile: &Profile) -> Decision {
    let totals = Totals::from_item(item);
    let mut review = if gear.slot == Slot::Boots {
        boots(&totals, gear, &rules.boots)
    } else {
        None
    }
    .or_else(|| general(item, gear, &totals, &rules.general));
    for criterion in &profile.review {
        if criterion.slot == gear.slot
            && criterion.minimum.contains_key(&Metric::Evasion)
            && !totals.0.contains_key(&Metric::Evasion)
        {
            review.get_or_insert_with(|| {
                Decision::review("profile.missing", "Missing displayed evasion for profile")
            });
        }
        if criterion.slot == gear.slot
            && criterion
                .minimum
                .iter()
                .all(|(&k, &min)| totals.get(k) >= min)
        {
            let reason = format!(
                "Profile match: {}",
                totals.describe(criterion.minimum.keys().copied())
            );
            if let Some(d) = &mut review {
                d.reasons.push(reason);
            } else {
                review = Some(Decision::review("profile.match", reason));
            }
        }
    }
    review
        .or_else(|| low_value(item, gear, &totals, &rules.disposal))
        .unwrap_or_else(|| {
            Decision::review("review.unmatched", "No confident disposal rule matched")
        })
}
