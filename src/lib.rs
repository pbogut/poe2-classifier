mod catalogue;
mod modifier;
mod parser;

pub use catalogue::Catalogue;
pub use modifier::{Kind, Modifier, Roll, Stat};
pub use parser::{Item, parse};
use serde::Serialize;

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Action {
    Review,
    Vendor,
    Disenchant,
    Salvage,
}

impl std::fmt::Display for Action {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Review => "REVIEW",
            Self::Vendor => "VENDOR",
            Self::Disenchant => "DISENCHANT",
            Self::Salvage => "SALVAGE",
        })
    }
}

#[derive(Debug, Serialize)]
pub struct Classification {
    pub name: String,
    pub base: Option<String>,
    pub action: Action,
    pub rule: &'static str,
    pub reasons: Vec<String>,
    pub stats: Stats,
}

#[derive(Debug, Serialize)]
pub struct Stats {
    pub dps: Option<f64>,
    pub prefixes: usize,
    pub suffixes: usize,
}

pub fn classify(input: &str) -> Vec<Classification> {
    classify_with(input, Catalogue::bundled())
}

pub fn classify_with(input: &str, catalogue: &Catalogue) -> Vec<Classification> {
    parse(input)
        .into_iter()
        .map(|item| {
            let (rule, reason) = match item.issue {
                _ if matches!(item.class.as_str(), "Tablet" | "Tablets") => {
                    ("protected.tablet", "Protected tablet")
                }
                Some(issue) => ("protected.incomplete", issue),
                None if catalogue.base(&item).is_none() => {
                    ("protected.base", "Unknown or ambiguous base")
                }
                None if item
                    .modifiers
                    .iter()
                    .any(|m| !catalogue.known_affix(&m.name, m.kind)) =>
                {
                    ("protected.modifier", "Unrecognised affix")
                }
                None => ("review.unmatched", "No confident disposal rule matched"),
            };
            Classification {
                stats: Stats {
                    dps: item.dps(),
                    prefixes: item.count(Kind::Prefix),
                    suffixes: item.count(Kind::Suffix),
                },
                name: item.name,
                base: item.base,
                action: Action::Review,
                rule,
                reasons: vec![reason.to_owned()],
            }
        })
        .collect()
}
