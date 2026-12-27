use crate::{Item, Kind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::LazyLock;

const FORMAT: u32 = 1;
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

    pub fn known_affix(&self, name: &str, kind: Kind) -> bool {
        let ty = match kind {
            Kind::Prefix => "prefix",
            Kind::Suffix => "suffix",
            _ => return true,
        };
        self.modifiers
            .values()
            .any(|m| m.generation_type == ty && m.name == name)
    }
}
