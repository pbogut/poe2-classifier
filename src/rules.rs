use crate::config::{Boots, Caster, Disposal, General, Metric, Preference};
use crate::equipment::{Equipment, Slot, defence_bonuses, increased_defences};
use crate::{Action, Catalogue, Item, Kind, Profile, Rules, Stat};
use std::collections::BTreeMap;

mod screening;
mod value;

pub(crate) fn inspection_failure(item: &Item, rule: &'static str, reason: &str) -> Decision {
    match (item.rarity.as_str(), rule) {
        ("Unique", _) => Decision::review("protected.unique", "Unique item"),
        ("Quest", _) => Decision::review("protected.quest", "Quest item"),
        (_, "protected.jewel" | "protected.tablet" | "protected.special" | "protected.class") => {
            Decision::review(rule, reason)
        }
        ("Currency", _) => Decision::review(rule, "Currency or exchange item"),
        _ => Decision::invalid(rule, reason),
    }
}

pub(crate) struct Decision {
    pub action: Action,
    pub rule: &'static str,
    pub reasons: Vec<String>,
}

impl Decision {
    pub fn invalid(rule: &'static str, reason: impl Into<String>) -> Self {
        Self {
            action: Action::Invalid,
            rule,
            reasons: vec![reason.into()],
        }
    }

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
            Self::CharmDurationPercent => "% increased charm duration",
        }
    }
}

#[derive(Default)]
struct Totals(BTreeMap<Metric, f64>);

impl Totals {
    fn get(&self, key: Metric) -> f64 {
        self.0.get(&key).copied().unwrap_or_default()
    }

    fn above_limit(&self, key: Metric, limit: u16) -> Option<Decision> {
        (self.get(key) > f64::from(limit)).then(|| {
            Decision::review(
                "review.unmatched",
                format!(
                    "{} exceeds the disposal limit of {limit}",
                    self.describe([key])
                ),
            )
        })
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

    fn from_item(item: &Item, gear: &Equipment, by_value: bool) -> Self {
        use Metric::*;
        let mut totals = Self::default();
        if let Some(charm) = &gear.charm {
            totals
                .0
                .insert(CharmDurationPercent, f64::from(charm.duration_percent));
            if let Some((key, value)) = charm.resistance {
                totals.0.insert(key, f64::from(value));
            }
        }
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
                "#% to Fire and Cold Resistances" if by_value => {
                    *totals.0.entry(FireResistance).or_default() += roll.value;
                    ColdResistance
                }
                "#% to Fire and Lightning Resistances" if by_value => {
                    *totals.0.entry(FireResistance).or_default() += roll.value;
                    LightningResistance
                }
                "#% to Cold and Lightning Resistances" if by_value => {
                    *totals.0.entry(ColdResistance).or_default() += roll.value;
                    LightningResistance
                }
                "#% to all Elemental Resistances" => {
                    for key in [FireResistance, ColdResistance, LightningResistance] {
                        *totals.0.entry(key).or_default() += roll.value;
                    }
                    continue;
                }
                "#% increased Movement Speed" => MovementSpeed,
                template if increased_defences(template).contains(&"Evasion Rating") => {
                    EvasionPercent
                }
                "#% increased Attack Speed" => AttackSpeed,
                "# to Strength" => Strength,
                "# to Dexterity" => Dexterity,
                "# to Intelligence" => Intelligence,
                "# to all Attributes" if by_value => {
                    for key in [Strength, Dexterity, Intelligence] {
                        *totals.0.entry(key).or_default() += roll.value;
                    }
                    continue;
                }
                "#% increased Spell Damage" => SpellDamage,
                "#% more Spell Damage" => MoreSpellDamage,
                "#% increased Cast Speed" => CastSpeed,
                "#% increased Physical Damage" => PhysicalPercent,
                "#% increased Duration" if !by_value && item.class == "Charms" => {
                    CharmDurationPercent
                }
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

fn boots(item: &Item, t: &Totals, gear: &Equipment, r: &Boots) -> Option<Decision> {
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
    } else if gear.open_prefixes > 0
        && speed == 0.
        && let Some(&es) = item.defences.get("Energy Shield")
        && es >= u32::from(r.open_prefix_energy_shield)
    {
        Some(Decision::review(
            "boots.open_prefix",
            format!("{es} energy shield and a free prefix for movement speed"),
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

fn shield(item: &Item, gear: &Equipment, t: &Totals, block: u8) -> Decision {
    use Metric::*;
    let top_block = item.modifiers.iter().any(|m| {
        m.kind == Kind::Prefix
            && m.tier == Some(1)
            && m.stats
                .iter()
                .any(|s| s.template == "#% increased Block chance")
    });
    let mut support = [Life, FireResistance, ColdResistance, LightningResistance]
        .into_iter()
        .filter(|&key| t.get(key) > 0.)
        .peekable();
    if top_block && support.peek().is_some() {
        let support = t.describe(support);
        return Decision::review(
            "shield.combination",
            format!(
                "{block}% block (T1 increased block chance), {support}, open prefixes: {}, open suffixes: {}",
                gear.open_prefixes, gear.open_suffixes
            ),
        );
    }
    // The catalogue has no base block chance to verify the displayed total.
    Decision::review(
        "protected.shield",
        format!("Shield with {block}% block chance"),
    )
}

fn general(
    item: &Item,
    gear: &Equipment,
    t: &Totals,
    r: &General,
    by_value: bool,
) -> Option<Decision> {
    if let Some(base) = &item.base
        && r.crafting_bases.contains(base)
    {
        return Some(Decision::review(
            "general.crafting_base",
            format!("{base} is on the protected crafting base list"),
        ));
    }
    if let Some(block) = item.block_chance {
        let decision = shield(item, gear, t, block);
        if !by_value || decision.rule == "shield.combination" {
            return Some(decision);
        }
    }
    let rolls = item
        .modifiers
        .iter()
        .filter(|m| matches!(m.kind, Kind::Prefix | Kind::Suffix))
        .filter_map(|m| {
            let tier = m.tier.filter(|&tier| tier <= r.triple_tier)?;
            let stat = m.stats.iter().find(|s| {
                if by_value {
                    value::desirable(gear.slot, s)
                } else {
                    desirable(gear.slot, s)
                }
            })?;
            Some((tier, stat))
        })
        .collect::<Vec<_>>();
    if rolls.len() >= 3
        || rolls
            .iter()
            .filter(|(tier, _)| *tier <= r.pair_tier)
            .count()
            >= 2
    {
        let mut reasons = rolls
            .into_iter()
            .map(|(tier, stat)| format!("T{tier} {}", stat.describe()))
            .collect::<Vec<_>>();
        if let Some(dps) = item.dps() {
            reasons.push(format!("{dps} raw DPS"));
        }
        return Some(Decision::review("general.combination", reasons.join(", ")));
    }
    use Metric::*;
    if by_value
        && t.get(ElementalResistance) >= 25.
        && item.modifiers.iter().any(|m| {
            m.kind == Kind::Prefix
                && m.tier == Some(1)
                && m.stats.iter().any(|s| {
                    s.template == "# to maximum Life"
                        && s.rolls[0].value >= f64::from(r.exceptional_life)
                })
        })
    {
        return Some(Decision::review(
            "defence.combination",
            format!("T1 life, {}", t.describe([Life, ElementalResistance])),
        ));
    }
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
        if by_value
            && matches!(
                key,
                FireResistance | ColdResistance | LightningResistance | Life
            )
            && (item.rarity != "Magic"
                || !item.modifiers.iter().any(|m| {
                    m.tier == Some(1) && m.stats.iter().any(|s| value::desirable(gear.slot, s))
                }))
        {
            continue;
        }
        if free > 0 && t.get(key) >= minimum.into() {
            return Some(Decision::review(
                "general.craft",
                format!("{} with room for another useful affix", t.describe([key])),
            ));
        }
    }
    None
}

#[derive(Clone, Copy, PartialOrd, Ord, PartialEq, Eq)]
enum Strength {
    Weak,
    Secondary,
    Protected,
}

fn strength(stat: &Stat, tier: u8, slot: Slot, r: &Disposal, isolated: bool) -> Strength {
    let template = stat.template.as_str();
    if r.allow_utility_rolls
        && matches!(
            template,
            "Leeches #% of Physical Damage as Life"
                | "Leeches #% of Physical Damage as Mana"
                | "Leech #% of Physical Attack Damage as Life"
                | "Leech #% of Physical Attack Damage as Mana"
        )
        && stat
            .rolls
            .iter()
            .all(|v| (v.value * 100.).round() / 100. == v.value)
    {
        return Strength::Weak;
    }
    if !stat.valid_disposal_rolls() {
        return Strength::Protected;
    }
    let within = |cap: u16| {
        stat.rolls
            .iter()
            .all(|v| (0.0..=f64::from(cap)).contains(&v.value))
    };
    let secondary = |weak, moderate, best_tier| {
        if tier > 3 && within(weak) {
            Strength::Weak
        } else if tier >= best_tier && within(moderate) {
            Strength::Secondary
        } else {
            Strength::Protected
        }
    };
    let cap = match template {
        // The item-level check already bounded these totals together.
        "# to maximum Life" | "# to maximum Mana" if isolated && tier >= 2 => {
            return Strength::Weak;
        }
        "#% to Fire Resistance" | "#% to Cold Resistance" | "#% to Lightning Resistance"
            if isolated && tier >= 3 =>
        {
            return Strength::Weak;
        }
        "#% reduced Attribute Requirements" | "#% increased Light Radius"
            if r.allow_utility_rolls =>
        {
            return Strength::Weak;
        }
        "# to maximum Life" => r.max_life,
        "# to maximum Mana" => r.max_mana,
        "# to Strength" | "# to Intelligence" | "# to Dexterity" => {
            return secondary(r.max_attribute, 27, 3);
        }
        "# to Evasion Rating" | "# to Armour" | "# to maximum Energy Shield" => r.max_flat_defence,
        template if !increased_defences(template).is_empty() => r.max_defence_percent,
        "#% to Fire Resistance" | "#% to Cold Resistance" | "#% to Lightning Resistance" => {
            r.max_elemental_resistance
        }
        "Adds # to # Physical Damage"
        | "Adds # to # Cold Damage"
        | "Adds # to # Lightning Damage"
        | "Adds # to # Fire Damage" => r.max_added_hit,
        "#% increased Attack Speed" if slot.attack_weapon() && r.allow_utility_rolls => {
            return secondary(r.max_attack_speed, r.max_attack_speed.min(13), 3);
        }
        "#% increased Attack Speed" => r.max_attack_speed,
        "#% to Critical Damage Bonus" if slot.attack_weapon() && r.allow_utility_rolls => 16,
        "Grants # Life per Enemy Hit" if r.allow_utility_rolls && tier >= 2 && within(4) => {
            return Strength::Weak;
        }
        "#% increased Physical Damage" if slot.attack_weapon() => {
            r.attack.as_ref().map_or(0, |a| a.max_physical_percent)
        }
        "#% increased Elemental Damage with Attacks" if slot.attack_weapon() => r
            .attack
            .as_ref()
            .map_or(0, |a| a.max_elemental_attack_percent),
        "#% increased Critical Hit Chance" if slot.attack_weapon() => r
            .attack
            .as_ref()
            .map_or(0, |a| a.max_increased_critical_percent),
        // weak_caster caps the totals for the specific weapon class.
        "#% more Spell Damage" | "#% increased Cast Speed" if slot == Slot::Caster => u16::MAX,
        "Adds # to # Cold damage to Attacks"
        | "Adds # to # Fire damage to Attacks"
        | "Adds # to # Lightning damage to Attacks"
        | "Adds # to # Physical Damage to Attacks" => r.max_added_hit.min(15),
        "# to Accuracy Rating" if r.allow_utility_rolls && within(40) => return Strength::Weak,
        "# to Accuracy Rating" if slot.attack_weapon() && r.allow_utility_rolls => {
            return secondary(170, 350, 3);
        }
        "# to Accuracy Rating" | "# to Stun Threshold" => return secondary(170, 250, 3),
        "# Life Regeneration per second" => return secondary(13, 18, 3),
        "#% reduced Attribute Requirements" | "#% increased Light Radius" => 55,
        "#% reduced Chill Duration on you"
        | "#% reduced Freeze Duration on you"
        | "#% reduced Shock duration on you"
        | "#% reduced Ignite Duration on you"
        | "#% reduced Poison Duration on you"
        | "#% reduced Duration of Bleeding on You" => return secondary(55, 55, 2),
        "#% increased Mana Regeneration Rate" | "#% increased Energy Shield Recharge Rate" => {
            return secondary(30, 50, 3);
        }
        "Gain # Life per enemy killed" | "Gain # Mana per enemy killed" => {
            return secondary(70, 70, 2);
        }
        _ => return Strength::Protected,
    };
    if tier > 3 && within(cap) {
        Strength::Weak
    } else {
        Strength::Protected
    }
}

fn weak_caster(item: &Item, totals: &Totals, rules: &Caster) -> Option<String> {
    let base = Catalogue::bundled().base(item)?;
    let (max_damage, max_speed) = match base.item_class.as_str() {
        "Wand" => (rules.max_wand_more_spell_percent, rules.max_wand_cast_speed),
        "Staff" => (
            rules.max_staff_more_spell_percent,
            rules.max_staff_cast_speed,
        ),
        _ => return None,
    };
    let damage = totals.get(Metric::MoreSpellDamage);
    let speed = totals.get(Metric::CastSpeed);
    // Icicle Staff's cold tag conflicts with its Firebolt link in the snapshot.
    if !base.implicits.is_empty()
        || item.base.as_deref() == Some("Icicle Staff")
        || damage > f64::from(max_damage)
        || speed > f64::from(max_speed)
        || damage > 0. && speed > 0.
    {
        return None;
    }
    let (level, name) = item
        .granted_skill
        .as_deref()?
        .strip_prefix("Level ")?
        .split_once(' ')?;
    let level = level.parse::<u8>().ok()?;
    if !(1..=rules.max_skill_level.min(20)).contains(&level) || name != base.skill.as_deref()? {
        return None;
    }
    Some(format!("Level {level} {name}, weak caster rolls"))
}

fn attack_limit(item: &Item, slot: Slot, r: &Disposal) -> Option<u16> {
    let Some(a) = &r.attack else {
        return Some(r.max_attack_dps);
    };
    let base = Catalogue::bundled().base(item)?;
    Some(match slot {
        Slot::Spear => a.max_spear_dps,
        Slot::Dagger => a.max_dagger_dps,
        Slot::Crossbow => a.max_crossbow_dps,
        Slot::Quarterstaff | Slot::Talisman => a.max_two_hand_melee_dps,
        Slot::Sword | Slot::Mace | Slot::Axe if base.item_class.starts_with("Two Hand ") => {
            a.max_two_hand_melee_dps
        }
        _ => r.max_attack_dps,
    })
}

fn isolated_armour(t: &Totals, r: &Disposal) -> bool {
    use Metric::*;
    let Some(caps) = &r.isolated else {
        return false;
    };
    let life = t.get(Life);
    let mana = t.get(Mana);
    let res = t.get(ElementalResistance);
    if life > caps.max_life.into()
        || mana > caps.max_mana.into()
        || res > caps.max_resistance.into()
    {
        return false;
    }
    match (life > r.max_life.into(), mana > r.max_mana.into()) {
        (true, true) => false,
        (false, false) => res > r.max_elemental_resistance.into(),
        _ => {
            res <= caps.supporting_resistance.into()
                && [FireResistance, ColdResistance, LightningResistance]
                    .iter()
                    .all(|&key| t.get(key) <= 30.)
        }
    }
}

// Descriptive only. Use the original settings and count hybrid affixes once.
pub(crate) fn review_category(item: &Item, gear: &Equipment, r: &Disposal) -> Option<&'static str> {
    if item.rarity == "Rare" && gear.open_prefixes + gear.open_suffixes > 2 {
        return Some("few_affixes");
    }
    let slot = gear.slot;
    let mut isolated = None;
    for block in item
        .modifiers
        .iter()
        .filter(|m| matches!(m.kind, Kind::Prefix | Kind::Suffix))
    {
        let tier = block.tier?;
        let mut stats = block
            .stats
            .iter()
            .filter(move |s| strength(s, tier, slot, r, false) != Strength::Weak)
            .peekable();
        if stats.peek().is_some() {
            if isolated.is_some() {
                return None;
            }
            isolated = Some(stats);
        }
    }
    let mut stats = isolated?;
    if slot.armour()
        && stats.any(|s| {
            matches!(
                s.template.as_str(),
                "# to Evasion Rating" | "# to Armour" | "# to maximum Energy Shield"
            ) || !increased_defences(&s.template).is_empty()
        })
    {
        Some("isolated_defence")
    } else if matches!(slot, Slot::Ring | Slot::Amulet | Slot::Belt)
        && stats.any(|s| s.template == "# to maximum Mana")
    {
        Some("isolated_mana")
    } else if slot.attack_weapon()
        && stats.any(|s| {
            matches!(
                s.template.as_str(),
                "Adds # to # Physical Damage"
                    | "Adds # to # Cold Damage"
                    | "Adds # to # Lightning Damage"
                    | "Adds # to # Fire Damage"
                    | "#% increased Physical Damage"
                    | "#% increased Elemental Damage with Attacks"
                    | "#% increased Attack Speed"
                    | "#% increased Critical Hit Chance"
                    | "#% to Critical Damage Bonus"
            )
        })
        && item.dps()? <= f64::from(attack_limit(item, slot, r)?)
        && crate::equipment::consistent_attack(item)
    {
        Some("low_dps_single_modifier")
    } else {
        None
    }
}

fn low_value(item: &Item, gear: &Equipment, t: &Totals, r: &Disposal) -> Option<Decision> {
    use Metric::{ElementalResistance, Life, Mana};
    if gear.requires_attack_screen {
        return None;
    }
    if item.rarity == "Normal" {
        // Inspection requires salvage material, no implicits and no modifiers.
        match gear.slot {
            Slot::Caster => {
                weak_caster(item, t, r.caster.as_ref()?)?;
            }
            slot if slot.armour() || slot == Slot::Focus => {
                defence_bonuses(item)?;
            }
            slot if slot.attack_weapon() && crate::equipment::consistent_attack(item) => (),
            _ => return None,
        }
        return Some(disposal(
            item,
            gear,
            r,
            "normal.salvage",
            "Plain normal equipment".into(),
        ));
    }
    if gear.slot == Slot::Charm {
        return Some(match item.charm.weak(item, r.max_charm_duration_percent?) {
            Some(reason) => disposal(item, gear, r, "charm.weak", reason),
            None => Decision::review(
                "protected.charm",
                "Check charm effect, duration and charges",
            ),
        });
    }
    let magic = item.rarity == "Magic";
    let open = gear.open_prefixes + gear.open_suffixes;
    if !magic && open > 2 {
        return Some(Decision::review(
            "review.unmatched",
            "Fewer than four explicit affixes on a rare item",
        ));
    }
    let isolated = !magic && gear.slot.armour() && isolated_armour(t, r);
    if !isolated {
        for (metric, limit) in [
            (Life, r.max_life),
            (Mana, r.max_mana),
            (ElementalResistance, r.max_elemental_resistance),
        ] {
            if let Some(review) = t.above_limit(metric, limit) {
                return Some(review);
            }
        }
    }
    let base = item.base.as_deref()?;
    let mut can_use_secondary = !magic && r.allow_moderate_secondary;
    for block in item
        .modifiers
        .iter()
        .filter(|m| matches!(m.kind, Kind::Prefix | Kind::Suffix))
    {
        // A full magic Greatbow can have excellent speed but very little damage.
        let speed_exception = magic
            && base == "Greatbow"
            && open == 0
            && item.modifiers.iter().any(|m| {
                m.kind == Kind::Prefix
                    && m.stats
                        .iter()
                        .any(|s| s.template.starts_with("Adds # to # "))
            })
            && block.kind == Kind::Suffix
            && block.stats.len() == 1
            && block.stats[0].template == "#% increased Attack Speed";
        if speed_exception
            && block.stats[0].rolls[0].value.fract() == 0.
            && block.stats[0].rolls[0].value <= f64::from(r.max_attack_speed)
        {
            continue;
        }
        let tier = block.tier?;
        let (strength, stat) = block
            .stats
            .iter()
            .map(|s| (strength(s, tier, gear.slot, r, isolated), s))
            .max_by_key(|(strength, _)| *strength)?;
        match strength {
            Strength::Weak => (),
            Strength::Secondary if can_use_secondary => can_use_secondary = false,
            _ => {
                return Some(Decision::review(
                    "review.unmatched",
                    format!("T{tier} {} needs review", stat.describe()),
                ));
            }
        }
    }
    if gear.slot.armour() {
        let b = Catalogue::bundled().base(item)?;
        if !b.implicits.is_empty() || !b.tags.iter().any(|tag| tag == "armour") {
            return None;
        }
        let Some(bonuses) = defence_bonuses(item) else {
            return Some(Decision::review(
                "protected.properties",
                "Missing or inconsistent displayed defences",
            ));
        };
        if bonuses.flat > r.max_flat_defence.into()
            || bonuses.percent > r.max_defence_percent.into()
        {
            return Some(Decision::review(
                "armour.defences",
                "Combined local defence bonuses exceed the weak roll limits",
            ));
        }
    }
    if gear.slot.attack_weapon() {
        if !crate::equipment::consistent_attack(item) {
            return Some(Decision::review(
                "protected.damage",
                "Displayed damage, critical chance, speed or reload time does not match local rolls",
            ));
        }
        if r.attack
            .as_ref()
            .is_some_and(|a| t.get(Metric::PhysicalPercent) > f64::from(a.max_physical_percent))
            || t.get(Metric::AttackSpeed) > 0.
                && item
                    .modifiers
                    .iter()
                    .flat_map(|m| &m.stats)
                    .any(|s| s.template == "#% increased Critical Hit Chance")
        {
            return None;
        }
    }
    let (rule, reason) = match base {
        _ if gear.slot == Slot::Caster => {
            ("caster.weak", weak_caster(item, t, r.caster.as_ref()?)?)
        }
        _ if gear.slot.attack_weapon() => {
            let limit = attack_limit(item, gear.slot, r)?;
            if let Some(review) = t.above_limit(Metric::Dps, limit) {
                return Some(review);
            }
            (
                "weapon.low_dps",
                format!(
                    "{:.2} raw DPS, weak damage rolls, {} open prefixes",
                    item.dps()?,
                    gear.open_prefixes
                ),
            )
        }
        _ if gear.slot.armour() => {
            if isolated {
                return Some(disposal(
                    item,
                    gear,
                    r,
                    "armour.isolated",
                    format!(
                        "{}, no other strong rolls",
                        t.describe([Life, Mana, ElementalResistance])
                    ),
                ));
            }
            let tiers = item
                .modifiers
                .iter()
                .filter_map(|m| m.tier)
                .map(|tier| format!("T{tier}"))
                .collect::<Vec<_>>()
                .join(", ");
            let ratings = item
                .defences
                .iter()
                .map(|(name, value)| format!("{value} {name}"))
                .collect::<Vec<_>>()
                .join(", ");
            (
                "armour.weak",
                format!(
                    "{ratings}, weak rolls ({tiers}), {}",
                    t.describe([Life, ElementalResistance])
                ),
            )
        }
        "Ruby Ring" | "Sapphire Ring" | "Topaz Ring" | "Lazuli Ring" | "Emerald Ring"
        | "Iron Ring" | "Amber Amulet" | "Jade Amulet" | "Lapis Amulet" | "Azure Amulet"
        | "Crimson Amulet" | "Lunar Amulet" => (
            "jewellery.weak",
            format!("Low rolls, {}", t.describe([Life, ElementalResistance])),
        ),
        _ => return None,
    };
    Some(disposal(item, gear, r, rule, reason))
}

fn disposal(
    item: &Item,
    gear: &Equipment,
    r: &Disposal,
    rule: &'static str,
    reason: String,
) -> Decision {
    let mut reasons = vec![reason];
    let action = if r.prefer_salvage
        && (item.quality.unwrap_or(0) > 0
            || !item.has_jewel_socket && item.sockets.unwrap_or(0) > 0)
        && !matches!(gear.slot, Slot::Ring | Slot::Amulet)
    {
        reasons.push(format!(
            "{} sockets, {}% quality",
            item.sockets.unwrap_or(0),
            item.quality.unwrap_or(0)
        ));
        Action::Salvage
    } else {
        match if item.rarity == "Normal" {
            Preference::Vendor
        } else if item.rarity == "Magic" {
            r.magic
        } else {
            r.rare
        } {
            Preference::Vendor => Action::Vendor,
            Preference::Disenchant => Action::Disenchant,
        }
    };
    Decision {
        action,
        rule,
        reasons,
    }
}

pub(crate) fn decide(item: &Item, gear: &Equipment, rules: &Rules, profile: &Profile) -> Decision {
    let totals = Totals::from_item(item, gear, rules.disposal.review_by_value);
    let mut review = if gear.slot == Slot::Boots {
        boots(item, &totals, gear, &rules.boots)
    } else {
        None
    }
    .or_else(|| {
        general(
            item,
            gear,
            &totals,
            &rules.general,
            rules.disposal.review_by_value,
        )
    });
    for criterion in &profile.review {
        if !rules.disposal.review_by_value
            && criterion.slot == gear.slot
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
    if rules.disposal.review_by_value {
        return review.unwrap_or_else(|| value::decide(item, gear, &totals, &rules.disposal));
    }
    let decision = review
        .or_else(|| low_value(item, gear, &totals, &rules.disposal))
        .unwrap_or_else(|| {
            Decision::review("review.unmatched", "No confident disposal rule matched")
        });
    if decision.rule == "review.unmatched"
        && let Some(screened) = screening::weak(item, gear, &totals, &rules.disposal)
    {
        return screened;
    }
    decision
}
