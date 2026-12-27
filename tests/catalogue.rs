use poe2_classifier::{Catalogue, classify};

#[test]
fn reference_items_are_known() {
    let batch = classify(include_str!("fixtures/real.txt"));
    assert!(!batch[0].rule.starts_with("protected."));
    assert_eq!(batch[1].rule, "protected.tablet");
    let unknown = classify(&include_str!("fixtures/real.txt").replace("Greatbow", "Mystery Bow"));
    assert_eq!(unknown[0].rule, "protected.base");
}

#[test]
fn reject_incompatible_or_incomplete_catalogue() {
    let mut data = Catalogue::bundled().clone();
    data.format += 1;
    assert!(Catalogue::decode(&serde_json::to_vec(&data).unwrap()).is_err());
    data.format -= 1;
    data.modifiers.remove("LocalAddedLightningDamage4");
    assert!(Catalogue::decode(&serde_json::to_vec(&data).unwrap()).is_err());
}
