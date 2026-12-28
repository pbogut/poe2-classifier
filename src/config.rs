use crate::equipment::Slot;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub(crate) boots: Boots,
    pub(crate) general: General,
    pub(crate) disposal: Disposal,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Boots {
    pub speed: u8,
    pub combined_speed: u8,
    pub combined_life: u16,
    pub combined_resistance: u16,
    pub high_life: u16,
    pub high_resistance: u16,
    pub open_prefix_resistance: u16,
    #[serde(default = "boot_energy_shield")]
    pub open_prefix_energy_shield: u16,
}

fn boot_energy_shield() -> u16 {
    150
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct General {
    #[serde(default = "crafting_bases")]
    pub crafting_bases: BTreeSet<String>,
    pub pair_tier: u8,
    pub triple_tier: u8,
    pub exceptional_life: u16,
    pub exceptional_resistance: u16,
    pub exceptional_physical_percent: u16,
    pub exceptional_spell_percent: u16,
    pub exceptional_more_spell_percent: u16,
}

fn crafting_bases() -> BTreeSet<String> {
    include_str!("../config/crafting-bases.txt")
        .lines()
        .map(str::to_owned)
        .collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Disposal {
    pub magic: Preference,
    pub rare: Preference,
    pub prefer_salvage: bool,
    #[serde(default)]
    pub allow_moderate_secondary: bool,
    #[serde(default)]
    pub allow_utility_rolls: bool,
    pub isolated: Option<Isolated>,
    pub max_charm_duration_percent: Option<u16>,
    pub max_attack_dps: u16,
    pub max_life: u16,
    pub max_elemental_resistance: u16,
    pub max_mana: u16,
    pub max_attribute: u16,
    pub max_flat_defence: u16,
    pub max_defence_percent: u16,
    pub max_added_hit: u16,
    pub max_attack_speed: u16,
    pub caster: Option<Caster>,
    pub attack: Option<Attack>,
    pub screening: Option<Screening>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Screening {
    pub min_item_level: u8,
    pub max_item_level: u8,
    pub salvage_normal: bool,
    pub magic: Option<MagicLimits>,
    pub attack: Option<AttackScreen>,
    pub rare: Option<RareLimits>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RareLimits {
    pub max_base_defence_percent: u16,
    pub max_more_spell_percent: u16,
    pub max_caster_mana: u16,
    pub max_mana_regeneration_percent: u16,
    pub max_exposure_percent: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AttackScreen {
    pub max_base_dps_percent: u16,
    pub max_class_limit_percent: u16,
    pub max_local_critical_percent: u16,
    pub max_critical_over_base_percent: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MagicLimits {
    pub max_support_mana: u16,
    pub max_support_attribute: u16,
    pub max_stun_threshold: u16,
    pub max_critical_damage: u16,
    pub max_projectile_speed: u16,
    pub max_quiver_critical_chance: u16,
}

impl Disposal {
    pub fn screening_for(&self, item: &crate::Item) -> Option<&Screening> {
        let level = item.level?;
        self.screening
            .as_ref()
            .filter(|s| (s.min_item_level..=s.max_item_level).contains(&level))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Isolated {
    pub max_life: u16,
    pub max_mana: u16,
    pub max_resistance: u16,
    pub supporting_resistance: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Attack {
    #[serde(default)]
    pub allow_base_critical: bool,
    pub max_spear_dps: u16,
    pub max_dagger_dps: u16,
    pub max_crossbow_dps: u16,
    pub max_two_hand_melee_dps: u16,
    pub max_physical_percent: u16,
    pub max_elemental_attack_percent: u16,
    pub max_increased_critical_percent: u16,
    pub max_displayed_critical_percent: u8,
    pub max_dagger_displayed_critical_percent: u8,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Caster {
    pub max_skill_level: u8,
    pub max_wand_more_spell_percent: u16,
    pub max_wand_cast_speed: u16,
    pub max_staff_more_spell_percent: u16,
    pub max_staff_cast_speed: u16,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "UPPERCASE")]
pub(crate) enum Preference {
    Vendor,
    Disenchant,
}

impl Rules {
    pub fn parse(text: &str) -> Result<Self, String> {
        let r: Rules = toml::from_str(text).map_err(|e| e.to_string())?;
        if r.disposal.screening.as_ref().is_some_and(|s| {
            s.min_item_level == 0 || s.min_item_level > s.max_item_level || s.max_item_level > 100
        }) {
            return Err("invalid screening item level range".into());
        }
        if r.general
            .crafting_bases
            .iter()
            .any(|name| !crate::Catalogue::bundled().bases.contains_key(name))
        {
            return Err("unknown base in general.crafting_bases".into());
        }
        if r.disposal.attack.as_ref().is_some_and(|a| {
            a.max_displayed_critical_percent > 100 || a.max_dagger_displayed_critical_percent > 100
        }) {
            return Err("displayed critical chance limits must be 0 through 100".into());
        }
        if r.general.pair_tier == 0
            || r.general.pair_tier > r.general.triple_tier
            || r.boots.combined_speed > r.boots.speed
        {
            return Err("invalid tier or movement speed thresholds".into());
        }
        Ok(r)
    }
}

impl Default for Rules {
    fn default() -> Self {
        Self::parse(include_str!("../config/rules.toml")).expect("invalid default rules")
    }
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub(crate) review: Vec<Criterion>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Criterion {
    pub slot: Slot,
    pub minimum: BTreeMap<Metric, f64>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Metric {
    Life,
    Mana,
    FireResistance,
    LightningResistance,
    ColdResistance,
    ChaosResistance,
    ElementalResistance,
    MovementSpeed,
    Evasion,
    EvasionPercent,
    AttackSpeed,
    Dps,
    Strength,
    Dexterity,
    Intelligence,
    SpellDamage,
    MoreSpellDamage,
    CastSpeed,
    PhysicalPercent,
    CharmDurationPercent,
}

impl Profile {
    pub fn parse(text: &str) -> Result<Self, String> {
        let p: Profile = toml::from_str(text).map_err(|e| e.to_string())?;
        if p.review.is_empty()
            || p.review.iter().any(|r| {
                r.minimum.is_empty()
                    || r.minimum.values().any(|v| !v.is_finite() || *v <= 0.0)
                    || (r.minimum.contains_key(&Metric::Dps) && !r.slot.attack_weapon())
                    || (r.minimum.contains_key(&Metric::CharmDurationPercent)
                        && r.slot != Slot::Charm)
            })
        {
            return Err(
                "expected positive review minimums, dps only for attack weapons and charm_duration_percent only for charms"
                    .into(),
            );
        }
        Ok(p)
    }
}
