use crate::{Catalogue, Item, Kind};
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    Bow,
    Crossbow,
    Mace,
    Caster,
    Quiver,
    Boots,
    Helmet,
    Gloves,
    Body,
    Ring,
    Amulet,
    Belt,
    Charm,
}

impl Slot {
    pub fn from_class(class: &str) -> Option<Self> {
        Some(match class {
            "Bow" => Self::Bow,
            "Crossbow" => Self::Crossbow,
            "One Hand Mace" | "Two Hand Mace" => Self::Mace,
            "Wand" | "Staff" | "Sceptre" => Self::Caster,
            "Quiver" => Self::Quiver,
            "Boots" => Self::Boots,
            "Helmet" => Self::Helmet,
            "Gloves" => Self::Gloves,
            "Body Armour" => Self::Body,
            "Ring" => Self::Ring,
            "Amulet" => Self::Amulet,
            "Belt" => Self::Belt,
            "UtilityFlask" => Self::Charm,
            _ => return None,
        })
    }

    pub fn attack_weapon(self) -> bool {
        matches!(self, Self::Bow | Self::Crossbow | Self::Mace)
    }

    pub fn armour(self) -> bool {
        matches!(self, Self::Body | Self::Gloves | Self::Helmet | Self::Boots)
    }
}

pub struct Equipment {
    pub slot: Slot,
    pub open_prefixes: usize,
    pub open_suffixes: usize,
}

pub type Protection<'a> = (&'static str, &'a str);
const UNKNOWN: Protection<'static> = (
    "protected.modifier",
    "Unrecognised or inconsistent modifier",
);
const CHANGED: Protection<'static> = ("protected.changed", "Catalogue definition needs review");

// For the ordinary bases and simple rolls accepted by the disposal rules,
// require the displayed defences to agree with the base and local bonuses.
pub fn consistent_defences(item: &Item) -> bool {
    if item.defences.is_empty() {
        return false;
    }
    let Some(base) = Catalogue::bundled().base(item) else {
        return false;
    };
    let p = &base.properties;
    let quality = 1.0 + f64::from(item.quality.unwrap_or(0)) / 100.;
    for (name, range, flat) in [
        ("Armour", &p.armour, "# to Armour"),
        ("Evasion Rating", &p.evasion, "# to Evasion Rating"),
        (
            "Energy Shield",
            &p.energy_shield,
            "# to maximum Energy Shield",
        ),
    ] {
        let Some(range) = range else { continue };
        let Some(&actual) = item.defences.get(name) else {
            return false;
        };
        let increased = format!("#% increased {name}");
        let mut added = 0.0;
        let mut percent = 0.0;
        for stat in item.modifiers.iter().flat_map(|m| &m.stats) {
            if stat.template == flat {
                added += stat.rolls[0].value;
            } else if stat.template == increased {
                percent += stat.rolls[0].value;
            }
        }
        let rating =
            |base: u32| ((f64::from(base) + added) * (1.0 + percent / 100.) * quality).round();
        if !(rating(range.min)..=rating(range.max)).contains(&f64::from(actual)) {
            return false;
        }
    }
    true
}

// Only called for disposal candidates with simple local flat damage and speed.
// The displayed DPS calculation is independent of this consistency check.
pub fn consistent_attack(item: &Item) -> bool {
    let Some(base) = Catalogue::bundled().base(item) else {
        return false;
    };
    let p = &base.properties;
    let (Some(min), Some(max), Some(ms)) =
        (p.physical_damage_min, p.physical_damage_max, p.attack_time)
    else {
        return false;
    };
    let mut physical = (f64::from(min), f64::from(max));
    let mut speed = 100.0;
    let mut components = 1;
    for stat in item
        .modifiers
        .iter()
        .filter(|m| matches!(m.kind, Kind::Prefix | Kind::Suffix))
        .flat_map(|m| &m.stats)
    {
        if stat.template == "#% increased Attack Speed" {
            speed += stat.rolls[0].value;
        } else if let Some(element) = stat
            .template
            .strip_prefix("Adds # to # ")
            .and_then(|s| s.strip_suffix(" Damage"))
        {
            let [a, b] = stat.rolls.as_slice() else {
                return false;
            };
            if element == "Physical" {
                physical.0 += a.value;
                physical.1 += b.value;
            } else {
                components += 1;
                if !matches!(item.damage.get(&element.to_lowercase()), Some(&(lo, hi))
                    if f64::from(lo) == a.value && f64::from(hi) == b.value)
                {
                    return false;
                }
            }
        }
    }
    let quality = 100.0 + f64::from(item.quality.unwrap_or(0));
    let expected = (
        (physical.0 * quality / 100.).round() as u32,
        (physical.1 * quality / 100.).round() as u32,
    );
    item.damage.len() == components
        && item.damage.get("physical") == Some(&expected)
        && item.aps_hundredths == Some((1000. * speed / f64::from(ms)).round() as u32)
}

pub fn inspect<'a>(item: &'a Item, data: &Catalogue) -> Result<Equipment, Protection<'a>> {
    if matches!(item.class.as_str(), "Jewel" | "Jewels") {
        return Err(("protected.jewel", "Jewels need individual evaluation"));
    }
    if matches!(
        item.class.as_str(),
        "Tablet" | "Tablets" | "Precursor Tablets"
    ) {
        return Err(("protected.tablet", "Protected tablet"));
    }
    if !matches!(item.rarity.as_str(), "Magic" | "Rare") {
        let reason = if item.rarity.is_empty() {
            item.issue.as_deref().unwrap_or("Missing Rarity")
        } else {
            "Only ordinary magic and rare gear is supported"
        };
        return Err(("protected.rarity", reason));
    }
    if let Some(issue) = item.issue.as_deref() {
        return Err(("protected.incomplete", issue));
    }
    let level = item
        .level
        .ok_or(("protected.incomplete", "Missing item level"))?;
    let base = data
        .base(item)
        .ok_or(("protected.base", "Unknown or ambiguous base"))?;
    let bundled = Catalogue::bundled();
    if Some(base) != bundled.base(item) {
        return Err(CHANGED);
    }
    let slot = Slot::from_class(&base.item_class)
        .ok_or(("protected.class", "Unsupported equipment class"))?;
    if !(65..=70).contains(&level) || base.drop_level > u16::from(level) {
        return Err(("protected.level", "Outside supported item levels"));
    }
    if item
        .base
        .as_deref()
        .is_some_and(|s| s.starts_with("Runeforged ") || s.starts_with("Runemastered "))
        || base.tags.iter().any(|tag| {
            matches!(
                tag.as_str(),
                "not_for_sale" | "demigods" | "hand_wraps" | "str_dex_int_armour"
            )
        })
        || base
            .implicits
            .iter()
            .any(|id| id.contains("PrefixSuffixAllowed"))
    {
        return Err(("protected.special", "Special base or affix limits"));
    }
    if item.quality.unwrap_or(0) > 20
        || item.sockets.unwrap_or(0) > 2
        || (matches!(slot, Slot::Ring | Slot::Amulet | Slot::Belt)
            && (item.quality.is_some() || item.sockets.is_some()))
    {
        return Err(("protected.special", "Exceptional quality or sockets"));
    }
    if !slot.attack_weapon()
        && (!item.damage.is_empty()
            || item.aps_hundredths.is_some()
            || item.critical_chance.is_some())
    {
        return Err(("protected.properties", "Unexpected equipment properties"));
    }
    if item.critical_chance.is_some_and(|chance| chance > 10.) {
        return Err(("protected.properties", "High critical hit chance"));
    }
    if item.granted_skill.is_some() && slot != Slot::Caster {
        return Err(("protected.skills", "Granted skill needs review"));
    }
    for (name, &rating) in &item.defences {
        let expected = match name.as_str() {
            "Evasion Rating" => &base.properties.evasion,
            "Armour" => &base.properties.armour,
            "Energy Shield" => &base.properties.energy_shield,
            _ => return Err(("protected.properties", "Unknown defence")),
        };
        if expected
            .as_ref()
            .is_none_or(|d| rating == 0 || rating < d.min)
        {
            return Err((
                "protected.properties",
                "Displayed defences conflict with the base",
            ));
        }
    }
    let limit = if item.rarity == "Magic" { 1 } else { 3 };
    let prefixes = item.count(Kind::Prefix);
    let suffixes = item.count(Kind::Suffix);
    if prefixes > limit
        || suffixes > limit
        || prefixes + suffixes == 0
        || (item.rarity == "Rare" && prefixes + suffixes < 3)
    {
        return Err((
            "protected.affixes",
            "Incomplete or inconsistent affix counts",
        ));
    }
    if slot.attack_weapon() {
        let p = &base.properties;
        if !matches!((item.damage.get("physical"), p.physical_damage_min, p.physical_damage_max),
            (Some(&(lo, hi)), Some(min), Some(max)) if lo >= min && hi >= max && min > 0)
            || !matches!((item.aps_hundredths, p.attack_time),
                (Some(aps), Some(ms)) if ms > 0 && (aps + 1) as u64 * u64::from(ms) >= 100_000)
        {
            return Err((
                "protected.damage",
                "Incomplete or inconsistent displayed attack properties",
            ));
        }
    }
    let mut groups = HashSet::new();
    let mut implicits = base.implicits.iter();
    for block in &item.modifiers {
        if block.tier.is_some_and(|tier| tier > 20)
            || block
                .tags
                .iter()
                .any(|tag| crate::parser::special_state(tag))
        {
            return Err(("protected.special", "Special modifier or unsupported tier"));
        }
        if block
            .stats
            .iter()
            .any(|s| s.template.contains("Level of") || s.template.contains("Levels of"))
        {
            return Err(("protected.skills", "Skill level modifier"));
        }
        match block.kind {
            Kind::Implicit => {
                let id = implicits.next().ok_or(UNKNOWN)?;
                let def = data.modifiers.get(id).ok_or(UNKNOWN)?;
                if Some(def) != bundled.modifiers.get(id) || !def.matches(block) {
                    return Err(UNKNOWN);
                }
            }
            Kind::Rune => return Err(("protected.rune", "Socketed rune needs review")),
            Kind::Prefix | Kind::Suffix => {
                let (id, def) = data.affix(block, base, level).ok_or(UNKNOWN)?;
                if block.tier != bundled.tier(id, base) || block.tier != data.tier(id, base) {
                    return Err(("protected.tier", "Unverified or inconsistent modifier tier"));
                }
                if !std::ptr::eq(bundled, data)
                    && bundled.affix(block, base, level) != Some((id, def))
                {
                    return Err(CHANGED);
                }
                if def.groups.iter().any(|g| !groups.insert(g)) {
                    return Err(("protected.affixes", "Conflicting affix groups"));
                }
                if slot.attack_weapon() {
                    for stat in &block.stats {
                        if let Some(element) = stat
                            .template
                            .strip_prefix("Adds # to # ")
                            .and_then(|s| s.strip_suffix(" Damage"))
                            && !item.damage.get(&element.to_lowercase()).is_some_and(|&(lo, hi)| {
                                matches!(stat.rolls.as_slice(), [a, b] if f64::from(lo) >= a.value && f64::from(hi) >= b.value)
                            })
                        {
                            return Err(("protected.damage", "Missing or inconsistent displayed damage component"));
                        }
                    }
                }
            }
        }
    }
    if implicits.next().is_some() {
        return Err(("protected.implicit", "Missing base implicit"));
    }
    Ok(Equipment {
        slot,
        open_prefixes: limit - prefixes,
        open_suffixes: limit - suffixes,
    })
}
