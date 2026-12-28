mod catalogue;
mod charm;
mod config;
mod equipment;
mod modifier;
mod parser;
mod rules;

pub use catalogue::Catalogue;
pub use config::{Profile, Rules};
pub use modifier::{Kind, Modifier, Roll, Stat};
pub use parser::{Item, parse};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Action {
    Review,
    Invalid,
    Vendor,
    Disenchant,
    Salvage,
}

impl std::fmt::Display for Action {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Review => "REVIEW",
            Self::Invalid => "INVALID",
            Self::Vendor => "VENDOR",
            Self::Disenchant => "DISENCHANT",
            Self::Salvage => "SALVAGE",
        })
    }
}

#[derive(Debug, Serialize)]
pub struct Classification {
    pub id: String,
    pub name: String,
    pub base: Option<String>,
    pub action: Action,
    pub rule: &'static str,
    /// Optional detail for grouping history without parsing human-readable reasons.
    #[serde(skip)]
    pub review_category: Option<&'static str>,
    pub reasons: Vec<String>,
    pub stats: Stats,
}

#[derive(Debug, Serialize)]
pub struct Stats {
    pub dps: Option<f64>,
    pub prefixes: usize,
    pub suffixes: usize,
    pub open_prefixes: Option<usize>,
    pub open_suffixes: Option<usize>,
}

pub fn classify(input: &str) -> Vec<Classification> {
    classify_with(input, Catalogue::bundled())
}

pub fn classify_with(input: &str, catalogue: &Catalogue) -> Vec<Classification> {
    classify_using(input, catalogue, &Rules::default(), &Profile::default())
}

pub fn classify_using(
    input: &str,
    catalogue: &Catalogue,
    rules: &Rules,
    profile: &Profile,
) -> Vec<Classification> {
    classify_items(&parse(input), catalogue, rules, profile)
}

/// Return one decision per parsed item, in input order.
pub fn classify_items(
    items: &[Item],
    catalogue: &Catalogue,
    rules: &Rules,
    profile: &Profile,
) -> Vec<Classification> {
    items
        .iter()
        .map(|item| {
            let check = equipment::inspect(item, catalogue, &rules.disposal);
            let decision = match &check {
                Err((rule, reason)) if rules.disposal.review_by_value => {
                    rules::inspection_failure(item, rule, reason)
                }
                Err((rule, reason)) => rules::Decision::review(rule, *reason),
                Ok(gear) => rules::decide(item, gear, rules, profile),
            };
            let affixes = check.as_ref().ok().filter(|_| item.rarity != "Normal");
            Classification {
                id: ulid::Ulid::generate().to_string(),
                review_category: match &check {
                    Ok(gear) if decision.rule == "review.unmatched" => {
                        rules::review_category(item, gear, &rules.disposal)
                    }
                    _ => None,
                },
                stats: Stats {
                    dps: item.dps(),
                    prefixes: item.count(Kind::Prefix),
                    suffixes: item.count(Kind::Suffix),
                    open_prefixes: affixes.map(|g| g.open_prefixes),
                    open_suffixes: affixes.map(|g| g.open_suffixes),
                },
                name: item.name.clone(),
                base: item.base.clone(),
                action: decision.action,
                rule: decision.rule,
                reasons: decision.reasons,
            }
        })
        .collect()
}
