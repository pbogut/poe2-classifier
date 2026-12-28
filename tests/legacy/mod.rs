//! Run the original disposal threshold suites with a pre-policy rules file.
use poe2_classifier::{Catalogue, Classification, Profile, Rules, classify_using};
use std::sync::LazyLock;

pub static DEFAULTS: LazyLock<String> =
    LazyLock::new(|| include_str!("../../config/rules.toml").replace("review_by_value = true", ""));

pub fn rules() -> Rules {
    Rules::parse(&DEFAULTS).unwrap()
}

pub fn classify(text: &str) -> Vec<Classification> {
    classify_with(text, Catalogue::bundled())
}

pub fn classify_with(text: &str, data: &Catalogue) -> Vec<Classification> {
    classify_using(text, data, &rules(), &Profile::default())
}
