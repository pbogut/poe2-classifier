use crate::catalogue::Base;
use crate::config::Disposal;
use crate::{Catalogue, Item, Kind};
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    Bow,
    Crossbow,
    Mace,
    Dagger,
    Spear,
    Sword,
    Axe,
    Claw,
    Flail,
    Quarterstaff,
    Talisman,
    Trap,
    Caster,
    Quiver,
    Shield,
    Focus,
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
            "Dagger" => Self::Dagger,
            "Spear" => Self::Spear,
            "One Hand Sword" | "Two Hand Sword" => Self::Sword,
            "One Hand Axe" | "Two Hand Axe" => Self::Axe,
            "Claw" => Self::Claw,
            "Flail" => Self::Flail,
            "Warstaff" => Self::Quarterstaff,
            "Talisman" => Self::Talisman,
            "TrapTool" => Self::Trap,
            "Wand" | "Staff" | "Sceptre" => Self::Caster,
            "Quiver" => Self::Quiver,
            "TowerShield" | "CrestShield" | "Targe" | "Buckler" => Self::Shield,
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
        matches!(
            self,
            Self::Bow
                | Self::Crossbow
                | Self::Mace
                | Self::Dagger
                | Self::Spear
                | Self::Sword
                | Self::Axe
                | Self::Claw
                | Self::Flail
                | Self::Quarterstaff
                | Self::Talisman
                | Self::Trap
        )
    }

    pub fn armour(self) -> bool {
        matches!(self, Self::Body | Self::Gloves | Self::Helmet | Self::Boots)
    }
}

pub struct Equipment {
    pub slot: Slot,
    pub defence_percent: Option<u64>,
    pub open_prefixes: usize,
    pub open_suffixes: usize,
    pub requires_attack_screen: bool,
}

pub type Protection<'a> = (&'static str, &'a str);
const UNKNOWN: Protection<'static> = (
    "protected.modifier",
    "Unrecognised or inconsistent modifier",
);
const CHANGED: Protection<'static> = ("protected.changed", "Catalogue definition needs review");

pub fn increased_defences(template: &str) -> &'static [&'static str] {
    match template {
        "#% increased Armour" => &["Armour"],
        "#% increased Evasion Rating" => &["Evasion Rating"],
        "#% increased Energy Shield" => &["Energy Shield"],
        "#% increased Armour and Evasion" => &["Armour", "Evasion Rating"],
        "#% increased Armour and Energy Shield" => &["Armour", "Energy Shield"],
        "#% increased Evasion and Energy Shield" => &["Evasion Rating", "Energy Shield"],
        _ => &[],
    }
}

#[derive(Default)]
pub struct DefenceBonuses {
    pub flat: u64,
    pub percent: u64,
    pub percent_of_base: u64,
}

// Verify every displayed defence and keep the largest bonus of each kind
// across ratings. Hybrid modifiers affect both ratings.
pub fn defence_bonuses(item: &Item) -> Option<DefenceBonuses> {
    if item.defences.is_empty() {
        return None;
    }
    let base = Catalogue::bundled().base(item)?;
    let p = &base.properties;
    let mut bonuses = DefenceBonuses::default();
    let quality = 100 + u64::from(item.quality.unwrap_or(0));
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
        let &actual = item.defences.get(name)?;
        let mut added = 0;
        let mut percent = 0;
        // Shield inspection and armour disposal require whole local defence bonuses.
        for stat in item.modifiers.iter().flat_map(|m| &m.stats) {
            if stat.template == flat {
                added += stat.rolls[0].value as u64;
            } else if increased_defences(&stat.template).contains(&name) {
                percent += stat.rolls[0].value as u64;
            }
        }
        // Apply both percentages before rounding half up, even on exact ties.
        let rating =
            |base: u32| ((u64::from(base) + added) * (100 + percent) * quality + 5000) / 10000;
        if !(rating(range.min)..=rating(range.max)).contains(&u64::from(actual)) {
            return None;
        }
        bonuses.flat = bonuses.flat.max(added);
        bonuses.percent = bonuses.percent.max(percent);
        if range.min == 0 {
            return None;
        }
        let relative = (100 * u64::from(actual)).div_ceil(u64::from(range.min));
        bonuses.percent_of_base = bonuses.percent_of_base.max(relative);
    }
    Some(bonuses)
}

// These implicits appear as a skill property instead of an implicit block.
fn implicit_skill(id: &str) -> Option<&'static str> {
    match id {
        "SpearImplicitDisplaySpearThrow1" => Some("Spear Throw"),
        "SwordImplicitDisplayOffHandParry1"
        | "DaggerImplicitGrantsOffHandParry1"
        | "BucklerImplicitDisplayParry1" => Some("Parry"),
        "ShieldImplicitDisplayRaiseShield1" => Some("Raise Shield"),
        "TrapImplicitDisplayShrapnelTrap1" => Some("Shrapnel Trap"),
        _ => None,
    }
}

const DIRK: &str = "DaggerImplicitLightningDamageAndElectricImpales1";

fn base_damage(base: &Base) -> Option<BTreeMap<String, (u32, u32)>> {
    let p = &base.properties;
    let (lo, hi) = (p.physical_damage_min?, p.physical_damage_max?);
    let mut damage = BTreeMap::new();
    // Both components are truncated separately before applying local modifiers.
    let mut physical = 100;
    if base.implicits.iter().any(|id| id == DIRK) {
        let percent = Catalogue::bundled()
            .modifiers
            .get(DIRK)?
            .lightning_conversion?;
        physical = 100u32.checked_sub(percent)?;
        damage.insert("lightning".into(), (lo * percent / 100, hi * percent / 100));
    }
    damage.insert(
        "physical".into(),
        (lo * physical / 100, hi * physical / 100),
    );
    Some(damage)
}

pub fn base_dps(base: &Base) -> Option<f64> {
    let damage: f64 = base_damage(base)?
        .values()
        .map(|&(min, max)| f64::from(min) + f64::from(max))
        .sum();
    Some(damage * 500. / f64::from(base.properties.attack_time?))
}

// RePoE omits reload times. Base hundredths from PoB2 Data/Bases/crossbow.lua.
fn consistent_reload(item: &Item, base: &Base, speed: f64) -> bool {
    let Some(actual) = item.reload_hundredths else {
        // Older copies of plain crossbows can omit the reload line.
        return base.item_class != "Crossbow" || base.implicits.is_empty();
    };
    let hundredths = match item.base.as_deref() {
        Some("Esoteric Crossbow" | "Extravagant Crossbow") => 95,
        Some("Dedalian Crossbow") => 85,
        Some("Makeshift Crossbow") => 80,
        Some("Painted Crossbow") => 60,
        Some("Robust Crossbow" | "Stout Crossbow" | "Sturdy Crossbow") => 75,
        _ => return false,
    };
    f64::from(actual) == (100. * f64::from(hundredths) / speed).round()
}

// Only called for disposal candidates with supported local rolls.
// The displayed DPS calculation is independent of this consistency check.
pub fn consistent_attack(item: &Item) -> bool {
    let Some(base) = Catalogue::bundled().base(item) else {
        return false;
    };
    let p = &base.properties;
    let (Some(mut damage), Some(crit), Some(ms)) =
        (base_damage(base), p.critical_strike_chance, p.attack_time)
    else {
        return false;
    };
    let mut speed = 100.0;
    let mut physical = 100.;
    let mut critical = 100.;
    for stat in item
        .modifiers
        .iter()
        .filter(|m| matches!(m.kind, Kind::Prefix | Kind::Suffix))
        .flat_map(|m| &m.stats)
    {
        match stat.template.as_str() {
            "#% increased Attack Speed" => speed += stat.rolls[0].value,
            "#% increased Physical Damage" => physical += stat.rolls[0].value,
            "#% increased Critical Hit Chance" => critical += stat.rolls[0].value,
            _ => (),
        }
        if let Some(element) = stat
            .template
            .strip_prefix("Adds # to # ")
            .and_then(|s| s.strip_suffix(" Damage"))
        {
            let [a, b] = stat.rolls.as_slice() else {
                return false;
            };
            let range = damage.entry(element.to_lowercase()).or_default();
            range.0 += a.value as u32;
            range.1 += b.value as u32;
        }
    }
    let quality = 100.0 + f64::from(item.quality.unwrap_or(0));
    let scale = |n: u32| (f64::from(n) * physical * quality / 10_000.).round() as u32;
    let range = damage.get_mut("physical").unwrap();
    *range = (scale(range.0), scale(range.1));
    item.damage == damage
        && consistent_reload(item, base, speed)
        && item.critical_chance == Some((f64::from(crit) * critical / 100.).round() / 100.)
        && item.aps_hundredths == Some((1000. * speed / f64::from(ms)).round() as u32)
}

pub fn inspect<'a>(
    item: &'a Item,
    data: &Catalogue,
    rules: &Disposal,
) -> Result<Equipment, Protection<'a>> {
    if matches!(item.class.as_str(), "Jewel" | "Jewels") {
        return Err(("protected.jewel", "Jewels need individual evaluation"));
    }
    if matches!(
        item.class.as_str(),
        "Tablet" | "Tablets" | "Precursor Tablets"
    ) {
        return Err(("protected.tablet", "Protected tablet"));
    }
    let normal = item.rarity == "Normal"
        && (rules.review_by_value
            || rules.prefer_salvage
                && rules.screening.as_ref().is_some_and(|s| s.salvage_normal)
                && (item.quality.unwrap_or(0) > 0 || item.sockets.unwrap_or(0) > 0));
    if !normal && !matches!(item.rarity.as_str(), "Magic" | "Rare") {
        let reason = if item.rarity.is_empty() {
            item.issue.as_deref().unwrap_or("Missing Rarity")
        } else {
            "Rarity or base outside disposal rules"
        };
        return Err(("protected.rarity", reason));
    }
    if let Some(issue) = item.issue.as_deref() {
        return Err(("protected.incomplete", issue));
    }
    if item.unidentified {
        return Err(("protected.special", "Unidentified item"));
    }
    if item.has_jewel_socket {
        return Err(("protected.special", "Item has a jewel socket"));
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
    if base.unresolved_skills {
        return Err(("protected.skills", "Multiple or unresolved granted skills"));
    }
    let slot = if (normal || rules.review_by_value) && base.item_class == "Focus" {
        Slot::Focus
    } else {
        Slot::from_class(&base.item_class)
            .ok_or(("protected.class", "Unsupported equipment class"))?
    };
    if normal
        && !rules.review_by_value
        && (!base.implicits.is_empty() || !item.modifiers.is_empty())
    {
        return Err(("protected.special", "Normal gear with modifiers"));
    }
    if base.drop_level > u16::from(level) {
        return Err((
            "protected.level",
            "Item level is below the base's minimum drop level",
        ));
    }
    if item.base.as_deref().is_some_and(|s| {
        s.starts_with("Runeforged ") || s.starts_with("Runemastered ") || s.starts_with("[DNT")
    }) || base.tags.iter().any(|tag| {
        matches!(
            tag.as_str(),
            "not_for_sale" | "demigods" | "hand_wraps" | "str_dex_int_armour"
        )
    }) || base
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
    if item.block_chance.is_some() != (slot == Slot::Shield) {
        return Err(("protected.properties", "Missing or unexpected block chance"));
    }
    if !slot.attack_weapon()
        && (!item.damage.is_empty()
            || item.aps_hundredths.is_some()
            || item.critical_chance.is_some())
    {
        return Err(("protected.properties", "Unexpected equipment properties"));
    }
    let attack = rules.attack.as_ref();
    let max_critical = match attack {
        Some(a) if slot == Slot::Dagger => a.max_dagger_displayed_critical_percent,
        Some(a) => a.max_displayed_critical_percent,
        None => 10,
    };
    let innate = base
        .properties
        .critical_strike_chance
        .map(|n| f64::from(n) / 100.);
    let screen = rules
        .screening
        .as_ref()
        .and_then(|s| s.attack.as_ref())
        .filter(|_| {
            !normal
                && slot.attack_weapon()
                && attack.is_some()
                && rules.allow_utility_rolls
                && rules.allow_moderate_secondary
        });
    let mut requires_attack_screen = false;
    if item
        .critical_chance
        .is_some_and(|chance| chance > f64::from(max_critical))
        && !(attack.is_some_and(|a| a.allow_base_critical) && item.critical_chance == innate)
    {
        // A small local increase can cross the display ceiling on a high-crit
        // base. Only the relative DPS check may accept it, after recalculation.
        if !matches!((screen, innate, item.critical_chance), (Some(s), Some(raw), Some(actual))
            if attack.is_some_and(|a| a.allow_base_critical)
            && raw <= f64::from(max_critical)
            && (actual * 100.).round() <= (raw * (100. + f64::from(s.max_critical_over_base_percent))).round())
        {
            return Err((
                if rules.review_by_value {
                    "weapon.critical"
                } else {
                    "protected.properties"
                },
                "High critical hit chance",
            ));
        }
        requires_attack_screen = true;
    }
    if slot.attack_weapon() {
        let special = ("protected.implicit", "Special weapon base or implicit");
        if base.skill.is_some() || !base.tags.iter().any(|t| t == "weapon") {
            return Err(special);
        }
        for id in &base.implicits {
            match id.as_str() {
                "BowImplicitMaximumQualityReducedRange1"
                | "BowImplicitMarkLimit1"
                | "BowImplicitRepeatChance1"
                | "QuarterstaffImplicitCurseLimit1"
                | "CrossbowImplicitMergingDoubleProjectiles1"
                | "CrossbowImplicitAimedShot1"
                | DIRK => (),
                "DaggerImplicitExtractAdditionalImpale1"
                | "SwordImplicitPurifyEnemyCorpses1"
                | "TalismanImplicitMarkEffect1"
                    if screen.is_some() =>
                {
                    requires_attack_screen = true
                }
                _ if implicit_skill(id).is_some() => (),
                _ => return Err(special),
            }
        }
    }
    let mut implicits = base.implicits.iter();
    let expected_skill = base.implicits.first().and_then(|id| implicit_skill(id));
    if expected_skill.is_some() {
        let id = implicits.next().unwrap();
        if data.modifiers.get(id) != bundled.modifiers.get(id) {
            return Err(CHANGED);
        }
    }
    if slot != Slot::Caster && item.granted_skill.as_deref() != expected_skill {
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
    let limit = if normal {
        0
    } else if item.rarity == "Magic" {
        1
    } else {
        3
    };
    let prefixes = item.count(Kind::Prefix);
    let suffixes = item.count(Kind::Suffix);
    if prefixes > limit
        || suffixes > limit
        || (!normal && prefixes + suffixes == 0)
        || (item.rarity == "Rare" && prefixes + suffixes < 3)
    {
        return Err((
            "protected.affixes",
            "Incomplete or inconsistent affix counts",
        ));
    }
    if slot.attack_weapon() {
        let p = &base.properties;
        if !matches!((item.damage.get("physical"), base_damage(base)),
            (Some(&(lo, hi)), Some(damage)) if lo >= damage["physical"].0 && hi >= damage["physical"].1 && damage["physical"].0 > 0)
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
            return Err((
                if rules.review_by_value {
                    "general.skills"
                } else {
                    "protected.skills"
                },
                "Skill level modifier",
            ));
        }
        if rules.review_by_value && !block.stats.iter().all(crate::Stat::valid_precision) {
            return Err(UNKNOWN);
        }
        match block.kind {
            Kind::Implicit => {
                let id = implicits.next().ok_or(UNKNOWN)?;
                let def = data.modifiers.get(id).ok_or(UNKNOWN)?;
                if !block.name.is_empty()
                    || block.tier.is_some()
                    || !rules.review_by_value
                        && !block.stats.iter().all(crate::Stat::valid_disposal_rolls)
                    || Some(def) != bundled.modifiers.get(id)
                    || !def.matches(block)
                {
                    return Err(UNKNOWN);
                }
            }
            Kind::Rune => return Err(("protected.rune", "Socketed rune needs review")),
            Kind::Prefix | Kind::Suffix => {
                if !rules.review_by_value
                    && slot == Slot::Shield
                    && !block.stats.iter().all(crate::Stat::valid_disposal_rolls)
                {
                    return Err(UNKNOWN);
                }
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
    let defence_percent = if slot == Slot::Shield
        || rules.review_by_value && (slot.armour() || slot == Slot::Focus)
    {
        Some(
            defence_bonuses(item)
                .ok_or((
                    "protected.properties",
                    "Missing or inconsistent displayed defences",
                ))?
                .percent_of_base,
        )
    } else {
        None
    };
    if rules.review_by_value && slot.attack_weapon() && !consistent_attack(item) {
        return Err((
            "protected.damage",
            "Cannot verify displayed weapon properties",
        ));
    }
    if rules.review_by_value && slot == Slot::Caster {
        let skill = item
            .granted_skill
            .as_deref()
            .and_then(|s| s.strip_prefix("Level "))
            .and_then(|s| s.split_once(' '));
        if !matches!(skill, Some((level, name)) if matches!(level.parse::<u8>(), Ok(1..=20)) && base.skill.as_deref() == Some(name))
        {
            return Err(("protected.skills", "Cannot verify the granted skill"));
        }
    }
    Ok(Equipment {
        slot,
        defence_percent,
        open_prefixes: limit - prefixes,
        open_suffixes: limit - suffixes,
        requires_attack_screen,
    })
}
