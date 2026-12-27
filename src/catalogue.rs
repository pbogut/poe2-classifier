use crate::{Item, Kind, Modifier, Stat};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

const FORMAT: u32 = 3;
const BUNDLED: &[u8] = include_bytes!("../data/catalogue.json");

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Catalogue {
    pub format: u32,
    pub sources: [String; 2],
    pub updated_unix: u64,
    pub bases: BTreeMap<String, Vec<Base>>,
    pub modifiers: BTreeMap<String, Definition>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Base {
    pub item_class: String,
    pub drop_level: u16,
    pub tags: Vec<String>,
    pub implicits: Vec<String>,
    pub properties: Properties,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Properties {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub physical_damage_min: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub physical_damage_max: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attack_time: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evasion: Option<Defence>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub armour: Option<Defence>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub energy_shield: Option<Defence>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Defence {
    pub min: u32,
    pub max: u32,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Definition {
    pub name: String,
    pub generation_type: String,
    pub required_level: u16,
    pub groups: Vec<String>,
    pub spawn_weights: Vec<Weight>,
    pub text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Weight {
    pub tag: String,
    pub weight: i32,
}

#[derive(Deserialize)]
struct RawBase {
    domain: String,
    name: String,
    release_state: String,
    #[serde(flatten)]
    base: Base,
}

#[derive(Deserialize)]
struct RawMod {
    domain: String,
    #[serde(flatten)]
    definition: Definition,
}

impl Catalogue {
    pub fn bundled() -> &'static Self {
        static DATA: LazyLock<Catalogue> =
            LazyLock::new(|| Catalogue::decode(BUNDLED).expect("invalid bundled catalogue"));
        &DATA
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, Box<dyn std::error::Error>> {
        let data: Self = serde_json::from_slice(bytes)?;
        data.validate()?;
        Ok(data)
    }

    pub fn from_sources(
        bases: &[u8],
        mods: &[u8],
        sources: [String; 2],
        updated_unix: u64,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let mut data = Self {
            format: FORMAT,
            sources,
            updated_unix,
            bases: BTreeMap::new(),
            modifiers: BTreeMap::new(),
        };
        let raw: BTreeMap<String, RawBase> = serde_json::from_slice(bases)?;
        for row in raw.into_values() {
            if row.domain == "item" && row.release_state == "released" && !row.name.is_empty() {
                data.bases.entry(row.name).or_default().push(row.base);
            }
        }
        let raw: BTreeMap<String, RawMod> = serde_json::from_slice(mods)?;
        let implicit_ids: std::collections::HashSet<_> = data
            .bases
            .values()
            .flatten()
            .flat_map(|b| &b.implicits)
            .collect();
        for (id, row) in raw {
            let def = row.definition;
            if implicit_ids.contains(&id)
                || (row.domain == "item"
                    && matches!(def.generation_type.as_str(), "prefix" | "suffix"))
            {
                data.modifiers.insert(id, def);
            }
        }
        data.validate()?;
        Ok(data)
    }

    fn validate(&self) -> Result<(), &'static str> {
        if self.format != FORMAT || self.sources.iter().any(String::is_empty) {
            return Err("unsupported catalogue format or missing metadata");
        }
        if self.bases.len() < 1000
            || self.modifiers.len() < 2000
            || self.bases.values().any(Vec::is_empty)
            || self.bases.values().flatten().any(|b| {
                b.item_class.is_empty()
                    || b.implicits
                        .iter()
                        .any(|id| !self.modifiers.contains_key(id))
            })
        {
            return Err("incomplete equipment data");
        }
        for (name, class) in [
            ("Greatbow", "Bow"),
            ("Leatherplate Boots", "Boots"),
            ("Ruby Ring", "Ring"),
        ] {
            if !matches!(self.bases.get(name).map(Vec::as_slice), Some([base]) if base.item_class == class)
            {
                return Err("missing or ambiguous reference base");
            }
        }
        for (id, name, kind) in [
            ("LocalAddedLightningDamage4", "Crackling", "prefix"),
            ("LocalIncreasedAttackSpeed5", "of Acclaim", "suffix"),
        ] {
            if !self.modifiers.get(id).is_some_and(|m| {
                m.name == name
                    && m.generation_type == kind
                    && m.text.as_ref().is_some_and(|t| !t.is_empty())
            }) {
                return Err("invalid reference modifier");
            }
        }
        let bow = &self.bases["Greatbow"][0].properties;
        if self.bases["Leatherplate Boots"][0]
            .properties
            .evasion
            .as_ref()
            .is_none_or(|v| v.min == 0 || v.max < v.min)
        {
            return Err("invalid reference armour properties");
        }
        if bow.physical_damage_min.is_none()
            || bow.physical_damage_max.is_none()
            || bow.attack_time.is_none_or(|t| t == 0)
        {
            return Err("invalid reference weapon properties");
        }
        Ok(())
    }

    pub fn base(&self, item: &Item) -> Option<&Base> {
        let [base] = self.bases.get(item.base.as_ref()?)?.as_slice() else {
            return None;
        };
        let class = match base.item_class.as_str() {
            "Boots" | "Gloves" => base.item_class.clone(),
            "Body Armour" => "Body Armours".to_owned(),
            "Warstaff" => "Quarterstaves".to_owned(),
            "Staff" => "Staves".to_owned(),
            class => format!("{class}s"),
        };
        (item.class == class || item.class == base.item_class).then_some(base)
    }

    pub(crate) fn affix(
        &self,
        block: &Modifier,
        base: &Base,
        level: u8,
    ) -> Option<(&str, &Definition)> {
        let ty = match block.kind {
            Kind::Prefix => "prefix",
            Kind::Suffix => "suffix",
            _ => return None,
        };
        let mut matches = self.modifiers.iter().filter(|(_, m)| {
            m.name == block.name
                && m.generation_type == ty
                && m.required_level <= u16::from(level)
                && m.eligible(base)
                && m.matches(block)
        });
        let (id, def) = matches.next()?;
        matches.next().is_none().then_some((id, def))
    }

    // RePoE's numbered series run from weakest to strongest. Count the
    // stronger entries on this base, including those above the item level.
    pub(crate) fn tier(&self, id: &str, base: &Base) -> Option<u8> {
        // Some IDs end in underscores, e.g. LifeRegeneration8_ and LifeRegeneration10__.
        fn split_step(id: &str) -> (&str, &str) {
            let id = id.trim_end_matches('_');
            let family = id.trim_end_matches(|c: char| c.is_ascii_digit());
            id.split_at(family.len())
        }

        let (prefix, number) = split_step(id);
        let step = number.parse::<u16>().ok()?;
        let mut steps = BTreeSet::new();
        for (key, def) in self
            .modifiers
            .range(prefix.to_owned()..)
            .take_while(|(k, _)| k.starts_with(prefix))
        {
            let (family, number) = split_step(key);
            if family == prefix && def.eligible(base) && !steps.insert(number.parse::<u16>().ok()?)
            {
                // Ambiguous steps cannot establish a trusted tier.
                return None;
            }
        }
        u8::try_from(1 + steps.iter().filter(|&&n| n > step).count()).ok()
    }
}

impl Definition {
    fn eligible(&self, base: &Base) -> bool {
        self.spawn_weights
            .iter()
            .find(|w| base.tags.contains(&w.tag))
            .is_some_and(|w| w.weight > 0)
    }

    pub(crate) fn matches(&self, block: &Modifier) -> bool {
        let Some(text) = &self.text else { return false };
        let mut unmatched: Vec<_> = block.stats.iter().collect();
        // RePoE's display order can differ from the clipboard for hybrid affixes.
        for line in text.lines() {
            let Some(expected) = source_stat(line) else {
                return false;
            };
            let Some(index) = unmatched.iter().position(|actual| {
                actual.template == expected.template
                    && actual.rolls.len() == expected.rolls.len()
                    && actual
                        .rolls
                        .iter()
                        .zip(&expected.rolls)
                        .all(|(roll, reference)| {
                            let (lo, hi) = reference
                                .range
                                .unwrap_or((reference.value, reference.value));
                            (lo..=hi).contains(&roll.value)
                                && roll.range.is_none_or(|range| range == (lo, hi))
                        })
            }) else {
                return false;
            };
            unmatched.swap_remove(index);
        }
        unmatched.is_empty()
    }
}

fn source_stat(line: &str) -> Option<Stat> {
    static LINK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\[(?:[^|\]]+\|)?([^\]]+)\]").unwrap());
    static RANGE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\((-?\d+(?:\.\d+)?)-(-?\d+(?:\.\d+)?)\)").unwrap());
    let text = LINK.replace_all(line, "$1");
    // Supply the minimum as a valid sample roll to reuse the clipboard parser.
    Stat::parse(&RANGE.replace_all(&text, "${1}($1-$2)"))
}
