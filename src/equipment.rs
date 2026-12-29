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
    pub charm: Option<crate::charm::Verified>,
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
        "#% increased Armour, Evasion and Energy Shield" => {
            &["Armour", "Evasion Rating", "Energy Shield"]
        }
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
    defences_on_base(item, Catalogue::bundled().base(item)?, false)
}

fn defences_on_base(item: &Item, base: &Base, by_value: bool) -> Option<DefenceBonuses> {
    if item.defences.is_empty() {
        return None;
    }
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
        // Compare in ten-thousandths. Copies can round exact halves either
        // way, but the legacy rules require the higher integer on a tie.
        let rating = |base: u32| (u64::from(base) + added) * (100 + percent) * quality;
        let shown = u64::from(actual) * 10_000;
        let min = rating(range.min);
        if shown + 5_000 < min
            || !by_value && shown + 5_000 == min
            || shown > rating(range.max) + 5_000
        {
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
fn implicit_skill(id: &str, by_value: bool) -> Option<&'static str> {
    match id {
        "SpearImplicitDisplaySpearThrow1" => Some("Spear Throw"),
        "SwordImplicitGrantsTwoHandParry1" if by_value => Some("Parry"),
        "SwordImplicitDisplayOffHandParry1"
        | "DaggerImplicitGrantsOffHandParry1"
        | "BucklerImplicitDisplayParry1" => Some("Parry"),
        "ShieldImplicitDisplayRaiseShield1" => Some("Raise Shield"),
        "TrapImplicitDisplayShrapnelTrap1" => Some("Shrapnel Trap"),
        _ => None,
    }
}

fn matches_levelled_skill(grant: Option<&str>, base: &Base) -> bool {
    let Some((level, name)) = grant
        .and_then(|s| s.strip_prefix("Level "))
        .and_then(|s| s.split_once(' '))
    else {
        return false;
    };
    // RePoE's skill link omits the final word shown on sceptres.
    let name = match (base.item_class.as_str(), name) {
        ("Sceptre", "Skeletal Warrior Minion") => "Skeletal Warrior",
        _ => name,
    };
    matches!(level.parse::<u8>(), Ok(1..=20)) && base.skill.as_deref() == Some(name)
}

const DIRK: &str = "DaggerImplicitLightningDamageAndElectricImpales1";

// RePoE local_weapon_implicit_hidden_%_base_damage_is_* (2026-12-28).
// Format 4 carries only lightning. Retain the other partial conversions
// here until they are part of the catalogue.
fn conversion(id: &str) -> Option<(&'static str, u32)> {
    Some(match id {
        "DaggerImplicitColdDamage1" => ("cold", 25),
        "SwordImplicitFireDamageAndIgniteSpeed1"
        | "SwordImplicitFireDamageAndIgniteSpeed2"
        | "TalismanImplicitFireDamageAndFlammability1" => ("fire", 30),
        "CrossbowImplicitFireDamageAndIgniteDuration1" | "TrapImplicitFireDamageAndSpread1" => {
            ("fire", 35)
        }
        "MaceImplicitFireDamage1" => ("fire", 50),
        _ => (
            "lightning",
            Catalogue::bundled()
                .modifiers
                .get(id)?
                .lightning_conversion?,
        ),
    })
}

// RePoE local_weapon_implicit_hidden_added_* adds to the display without
// converting any of the weapon's physical damage.
fn innate_damage(id: &str) -> Option<(&'static str, (u32, u32))> {
    match id {
        "BowImplicitBaseChaosDamage1" => Some(("chaos", (7, 19))),
        "BowImplicitBaseChaosDamage2" => Some(("chaos", (14, 32))),
        "BowImplicitBaseChaosDamage3" => Some(("chaos", (28, 64))),
        "QuarterstaffImplicitBaseLightningDamage1" => Some(("lightning", (1, 35))),
        "QuarterstaffImplicitBaseLightningDamage2" => Some(("lightning", (1, 75))),
        "QuarterstaffImplicitBaseLightningDamage3" => Some(("lightning", (1, 100))),
        _ => None,
    }
}

fn base_damage(base: &Base) -> Option<BTreeMap<String, (u32, u32)>> {
    let p = &base.properties;
    let (lo, hi) = (p.physical_damage_min?, p.physical_damage_max?);
    let mut damage = BTreeMap::new();
    // Both components are truncated separately before applying local modifiers.
    let mut physical = 100;
    for id in &base.implicits {
        if let Some((element, range)) = innate_damage(id) {
            damage.insert(element.into(), range);
            continue;
        }
        let Some((element, percent)) = conversion(id) else {
            continue;
        };
        if physical != 100 {
            return None;
        }
        physical = 100u32.checked_sub(percent)?;
        damage.insert(element.into(), (lo * percent / 100, hi * percent / 100));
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
fn consistent_reload(item: &Item, base: &Base, speed: f64, by_value: bool) -> bool {
    let Some(actual) = item.reload_hundredths else {
        // Older copies of plain crossbows can omit the reload line.
        return base.item_class != "Crossbow"
            || base.implicits.is_empty()
            || by_value && base.tags.iter().any(|t| t == "cannon");
    };
    let hundredths = match item.base.as_deref() {
        Some("Esoteric Crossbow" | "Extravagant Crossbow") => 95,
        Some("Dedalian Crossbow") => 85,
        Some("Makeshift Crossbow") => 80,
        Some("Painted Crossbow") => 60,
        Some("Robust Crossbow" | "Stout Crossbow" | "Sturdy Crossbow") => 75,
        _ if !by_value => return false,
        Some("Construct Crossbow" | "Bleak Crossbow" | "Desolate Crossbow") => 100,
        Some("Cumbrous Crossbow") => 90,
        Some(
            "Tense Crossbow" | "Blackfire Crossbow" | "Piercing Crossbow" | "Taut Crossbow"
            | "Flexed Crossbow" | "Infernal Crossbow" | "Elegant Crossbow",
        ) => 85,
        Some("Dyad Crossbow" | "Twin Crossbow" | "Gemini Crossbow") => 80,
        Some("Bombard Crossbow" | "Cannonade Crossbow" | "Siege Crossbow") => 75,
        Some("Alloy Crossbow" | "Intricate Crossbow" | "Conscripted Instrument") => 70,
        Some("Varnished Crossbow" | "Engraved Crossbow") => 60,
        _ => return false,
    };
    f64::from(actual) == (100. * f64::from(hundredths) / speed).round()
}

pub fn consistent_attack(item: &Item) -> bool {
    Catalogue::bundled()
        .base(item)
        .is_some_and(|base| verify_attack(item, base, false))
}

fn verify_attack(item: &Item, base: &Base, by_value: bool) -> bool {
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
        .filter(|m| m.kind != Kind::Implicit)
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
    // Copies can round exact half points in either direction. Keep the
    // original half-up requirement for the legacy per-roll checks.
    let scale = |n: u32, actual: u32| {
        let value = f64::from(n) * physical * quality / 10_000.;
        if by_value && value - f64::from(actual) == 0.5 {
            actual
        } else {
            value.round() as u32
        }
    };
    let Some(&(lo, hi)) = item.damage.get("physical") else {
        return false;
    };
    let range = damage.get_mut("physical").unwrap();
    *range = (scale(range.0, lo), scale(range.1, hi));
    let crit_hundredths = f64::from(crit) * critical / 100.;
    let (aps_hundredths, crit_hundredths) = if by_value {
        // The display uses the adjusted interval in whole milliseconds:
        // 833 ms at +12% becomes 743 ms, or 1.35 attacks per second.
        let attack_ms = (f64::from(ms) * 100. / speed).floor();
        (100_000. / attack_ms, crit_hundredths.round_ties_even())
    } else {
        // Preserve the original direct rate and half-up rounding for legacy rules.
        (1000. * speed / f64::from(ms), crit_hundredths.round())
    };
    item.damage == damage
        && consistent_reload(item, base, speed, by_value)
        && item.critical_chance == Some(crit_hundredths / 100.)
        && item.aps_hundredths == Some(aps_hundredths.round() as u32)
}

// Common fixed effects from PoB2 Data/ModRunes.lua, revision 3d6df1a6.
// The clipboard can combine two runes in one line. Both damage endpoints
// must be possible with the same pair of runes.
fn rune_sockets(stat: &crate::Stat, slot: Slot, base: &Base) -> Option<usize> {
    if stat.rolls.iter().any(|r| r.range.is_some()) {
        return None;
    }
    let armour = slot.armour() || matches!(slot, Slot::Shield | Slot::Focus);
    let caster = matches!(base.item_class.as_str(), "Wand" | "Staff");
    let weapon = slot.attack_weapon();
    let options: &[(u32, u32)] = match stat.template.as_str() {
        "# to maximum Life" if armour => &[(30, 0), (60, 0), (75, 0), (90, 0)],
        "# to maximum Mana" if armour => &[(20, 0), (30, 0), (40, 0), (50, 0)],
        "# to maximum Mana" if caster => &[(45, 0), (60, 0), (75, 0), (90, 0)],
        "# to Strength" | "# to Dexterity" | "# to Intelligence"
            if weapon || armour || slot == Slot::Caster =>
        {
            &[(6, 0), (9, 0), (12, 0), (15, 0)]
        }
        "#% to Fire Resistance" | "#% to Lightning Resistance" | "#% to Cold Resistance"
            if armour =>
        {
            &[(10, 0), (14, 0), (18, 0), (22, 0)]
        }
        "#% increased Mana Regeneration Rate" if armour => &[(12, 0), (15, 0), (18, 0), (21, 0)],
        "#% increased Mana Regeneration Rate" if caster => &[(20, 0), (25, 0), (30, 0), (35, 0)],
        "# to Stun and Ailment Threshold" if armour => &[(50, 0), (80, 0), (110, 0), (140, 0)],
        "Regenerate #% of maximum Life per second" if armour => {
            &[(35, 0), (40, 0), (45, 0), (50, 0)]
        }
        "#% increased Armour, Evasion and Energy Shield" if armour => {
            &[(14, 0), (16, 0), (18, 0), (20, 0)]
        }
        "Gain # Life per enemy killed" if weapon => &[(15, 0), (25, 0), (35, 0), (45, 0)],
        "Gain # Mana per enemy killed" if weapon => &[(10, 0), (20, 0), (30, 0), (40, 0)],
        "#% increased Physical Damage" if weapon => &[(14, 0), (16, 0), (18, 0), (20, 0)],
        "Leeches #% of Physical Damage as Life" | "Leeches #% of Physical Damage as Mana"
            if weapon =>
        {
            &[(5, 0), (6, 0), (7, 0), (8, 0)]
        }
        "Adds # to # Fire Damage" if weapon => &[(4, 6), (7, 11), (13, 16), (17, 20)],
        "Adds # to # Lightning Damage" if weapon => &[(1, 10), (1, 20), (1, 30), (1, 40)],
        "Adds # to # Cold Damage" if weapon => &[(3, 5), (6, 10), (9, 15), (16, 20)],
        "Adds # to # Physical Damage" if weapon => &[(3, 4), (6, 9), (9, 12)],
        _ => return None,
    };
    let matches = |a, b| match stat.rolls.as_slice() {
        [v] if stat.template.starts_with("Regenerate ") => v.value == f64::from(a) / 100.,
        [v] => v.value == f64::from(a),
        [lo, hi] => lo.value == f64::from(a) && hi.value == f64::from(b),
        _ => false,
    };
    if options.iter().any(|&(a, b)| matches(a, b)) {
        return Some(1);
    }
    options
        .iter()
        .any(|&(a, b)| options.iter().any(|&(c, d)| matches(a + c, b + d)))
        .then_some(2)
}

pub fn inspect<'a>(
    item: &'a Item,
    data: &Catalogue,
    rules: &Disposal,
) -> Result<Equipment, Protection<'a>> {
    if matches!(item.class.as_str(), "Jewel" | "Jewels") {
        return Err(("protected.jewel", "Jewels need individual evaluation"));
    }
    if item.class == "Support Gems" && item.rarity == "Gem" && item.issue.is_none() {
        return Err(("protected.class", "Support gem"));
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
    if item.class == "Waystones" {
        return Err(("protected.class", "Waystone"));
    }
    if item.unidentified {
        return Err(("protected.special", "Unidentified item"));
    }
    if item.has_jewel_socket && !rules.review_by_value {
        return Err(("protected.special", "Item has a jewel socket"));
    }
    let level = item
        .level
        .ok_or(("protected.incomplete", "Missing item level"))?;
    let gear = inspect_bases(item, data, level, rules)?;
    if item.corrupted {
        return Err(("protected.special", "Corrupted item"));
    }
    Ok(gear)
}

fn inspect_bases<'a>(
    item: &'a Item,
    data: &Catalogue,
    level: u8,
    rules: &Disposal,
) -> Result<Equipment, Protection<'a>> {
    let unknown = ("protected.base", "Unknown or ambiguous base");
    let name = item.base.as_ref().ok_or(unknown)?;
    let rows = data.bases.get(name).ok_or(unknown)?;
    let bundled = Catalogue::bundled();
    if Some(rows) != bundled.bases.get(name) {
        return Err(CHANGED);
    }
    if let [base] = rows.as_slice() {
        return if Catalogue::matches_class(base, item) {
            inspect_base(item, base, data, level, rules)
        } else {
            Err(unknown)
        };
    }
    if !rules.review_by_value {
        return Err(unknown);
    }
    // Same-name variants may differ in their implicit, granted skill or
    // defence ratings. Never pick one by order or assume the lowest base.
    let mut verified = None;
    let mut special = None;
    let mut invalid = false;
    for base in rows
        .iter()
        .filter(|base| base.drop_level <= u16::from(level) && Catalogue::matches_class(base, item))
    {
        match inspect_base(item, base, data, level, rules) {
            Ok(_) if verified.is_some() => return Err(unknown),
            Ok(gear) => verified = Some(gear),
            Err(reason @ ("protected.special", _)) => special = Some(reason),
            Err(_) => invalid = true,
        }
    }
    verified.ok_or(if invalid {
        unknown
    } else {
        special.unwrap_or(unknown)
    })
}

fn inspect_base<'a>(
    item: &'a Item,
    base: &Base,
    data: &Catalogue,
    level: u8,
    rules: &Disposal,
) -> Result<Equipment, Protection<'a>> {
    let bundled = Catalogue::bundled();
    let normal = item.rarity == "Normal";
    if base.drop_level > u16::from(level) {
        return Err((
            "protected.level",
            "Item level is below the base's minimum drop level",
        ));
    }
    // A fractured affix applies to the copy regardless of its base variant.
    if item
        .modifiers
        .iter()
        .any(|m| m.tags.iter().any(|tag| crate::parser::special_state(tag)))
    {
        return Err(("protected.special", "Special modifier"));
    }
    if item.critical_chance == Some(0.)
        && (!rules.review_by_value || base.properties.critical_strike_chance != Some(0))
    {
        return Err((
            "protected.incomplete",
            "Unexpected zero critical hit chance",
        ));
    }
    if rules.review_by_value {
        let bejewelled = base
            .implicits
            .iter()
            .any(|id| id == "SwordImplicitBejewelledDummyStat1");
        if item.has_jewel_socket != bejewelled || item.has_jewel_socket && item.sockets != Some(1) {
            return Err((
                "protected.properties",
                "Jewel sockets do not match the base",
            ));
        }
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
    if item.base.as_deref().is_some_and(|s| {
        s.starts_with("Runeforged ")
            || s.starts_with("Runemastered ")
            || s.starts_with("[DNT")
            || rules.review_by_value && s.starts_with("Random ")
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
    if !rules.review_by_value
        && item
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
            return Err(("protected.properties", "High critical hit chance"));
        }
        requires_attack_screen = true;
    }
    if slot.attack_weapon() {
        let special = ("protected.implicit", "Special weapon base or implicit");
        if !base.tags.iter().any(|t| t == "weapon") {
            return Err(special);
        }
        if (base.skill.is_some() || item.additional_skill.is_some())
            && !(rules.review_by_value
                && slot == Slot::Trap
                && matches_levelled_skill(item.additional_skill.as_deref(), base))
        {
            return Err(("protected.skills", "Missing or unexpected additional skill"));
        }
        for id in &base.implicits {
            if rules.review_by_value {
                if data.modifiers.get(id) != bundled.modifiers.get(id) {
                    return Err(CHANGED);
                }
                continue;
            }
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
                _ if implicit_skill(id, false).is_some() => (),
                _ => return Err(special),
            }
        }
    }
    let mut implicits = base.implicits.iter().filter(|id| {
        // Check hidden weapon effects against the damage display instead.
        // The trap effect is zero in RePoE.
        !rules.review_by_value
            || !(id.as_str() == "TrapImplicitAlliesGainLife1"
                || (conversion(id).is_some() || innate_damage(id).is_some())
                    && bundled.modifiers[*id].text.is_none())
    });
    let expected_skill = base
        .implicits
        .first()
        .and_then(|id| implicit_skill(id, rules.review_by_value));
    if expected_skill.is_some() {
        let id = implicits.next().unwrap();
        if data.modifiers.get(id) != bundled.modifiers.get(id) {
            return Err(CHANGED);
        }
    }
    let offhand = rules.review_by_value
        && matches!(base.item_class.as_str(), "One Hand Sword" | "Dagger")
        && expected_skill == Some("Parry")
        && item.granted_skill.is_none();
    if slot != Slot::Caster && !offhand && item.granted_skill.as_deref() != expected_skill {
        return Err(("protected.skills", "Missing or unexpected granted skill"));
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
    // Ordinary belts can display a rolled slot count in addition to the
    // catalogue implicit. Fixed-slot belts already list it in the catalogue.
    let mut rolled_slots = rules.review_by_value
        && slot == Slot::Belt
        && !base
            .implicits
            .iter()
            .any(|id| id == "BeltImplicitCharmSlots1");
    let mut sockets = if item.has_jewel_socket {
        0
    } else {
        item.sockets.unwrap_or_default()
    };
    for block in &item.modifiers {
        if block.tier.is_some_and(|tier| tier > 20) {
            return Err(if rules.review_by_value {
                ("protected.tier", "Unsupported modifier tier")
            } else {
                ("protected.special", "Special modifier or unsupported tier")
            });
        }
        if !rules.review_by_value
            && block
                .stats
                .iter()
                .any(|s| s.template.contains("Level of") || s.template.contains("Levels of"))
        {
            return Err(("protected.skills", "Skill level modifier"));
        }
        if rules.review_by_value && !block.stats.iter().all(crate::Stat::valid_precision) {
            return Err(UNKNOWN);
        }
        match block.kind {
            Kind::Implicit => {
                if rolled_slots
                    && block.name.is_empty()
                    && block.tier.is_none()
                    && let [stat] = block.stats.as_slice()
                    && let [roll] = stat.rolls.as_slice()
                    && (roll.range == Some((1., 2.)) || roll.range.is_none() && roll.value == 1.)
                    && matches!(
                        (stat.template.as_str(), roll.value),
                        ("Has # Charm Slot", 1.) | ("Has # Charm Slots", 2.)
                    )
                {
                    rolled_slots = false;
                    continue;
                }
                let id = implicits.next().ok_or(UNKNOWN)?;
                let def = data.modifiers.get(id).ok_or(UNKNOWN)?;
                if !block.name.is_empty()
                    || block.tier.is_some()
                    || !rules.review_by_value
                        && !block.stats.iter().all(crate::Stat::valid_disposal_rolls)
                    || Some(def) != bundled.modifiers.get(id)
                    || !def.matches(block)
                    || rules.review_by_value && block.stats.iter().any(|stat| {
                        stat.template == "Has # Sockets"
                            && !matches!(stat.rolls.as_slice(), [n] if item.sockets == Some(n.value as usize))
                    })
                {
                    return Err(UNKNOWN);
                }
            }
            Kind::Rune if rules.review_by_value => {
                let invalid = (
                    "protected.rune",
                    "Unsupported rune or inconsistent socket count",
                );
                if !block.name.is_empty() || block.tier.is_some() {
                    return Err(invalid);
                }
                for stat in &block.stats {
                    let needed = rune_sockets(stat, slot, base).ok_or(invalid)?;
                    sockets = sockets.checked_sub(needed).ok_or(invalid)?;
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
            defences_on_base(item, base, rules.review_by_value)
                .ok_or((
                    "protected.properties",
                    "Missing or inconsistent displayed defences",
                ))?
                .percent_of_base,
        )
    } else {
        None
    };
    if rules.review_by_value && slot.attack_weapon() && !verify_attack(item, base, true) {
        return Err((
            "protected.damage",
            "Cannot verify displayed weapon properties",
        ));
    }
    if rules.review_by_value && slot == Slot::Caster {
        // The snapshot links Firebolt to a cold-only base as well as a fire base.
        if base.skill.as_deref() == Some("Firebolt")
            && base.tags.iter().any(|tag| tag == "cold_implicit_skill")
        {
            return Err((
                "protected.skills",
                "Granted skill conflicts with the base's skill tags",
            ));
        }
        if !matches_levelled_skill(item.granted_skill.as_deref(), base) {
            return Err(("protected.skills", "Cannot verify the granted skill"));
        }
        if base.item_class == "Sceptre" {
            // All ordinary sceptres in PoB2 Data/Bases/sceptre.lua have 100 base Spirit.
            let bonus = item
                .modifiers
                .iter()
                .flat_map(|m| &m.stats)
                .filter(|s| s.template == "#% increased Spirit")
                .map(|s| s.rolls[0].value as u32)
                .sum::<u32>();
            if item.spirit != Some(100 + bonus) {
                return Err((
                    "protected.properties",
                    "Missing or inconsistent displayed Spirit",
                ));
            }
        }
    }
    let charm = if rules.review_by_value && slot == Slot::Charm {
        Some(item.charm.verify(item, true).ok_or((
            "protected.charm",
            "Cannot verify charm effect, duration or charges",
        ))?)
    } else {
        None
    };
    Ok(Equipment {
        slot,
        charm,
        defence_percent,
        open_prefixes: limit - prefixes,
        open_suffixes: limit - suffixes,
        requires_attack_screen,
    })
}
