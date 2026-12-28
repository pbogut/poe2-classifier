use poe2_classifier::{Action, Catalogue, classify, classify_with};

#[test]
fn reference_items_are_known() {
    let batch = classify(include_str!("fixtures/real.txt"));
    assert!(!batch[0].rule.starts_with("protected."));
    assert_eq!(batch[1].rule, "protected.tablet");
    let unknown = classify(&include_str!("fixtures/real.txt").replace("Greatbow", "Mystery Bow"));
    assert_eq!(unknown[0].rule, "protected.base");
    let mut changed = Catalogue::bundled().clone();
    changed.bases.get_mut("Greatbow").unwrap()[0].unresolved_skills = true;
    assert_eq!(
        classify_with(include_str!("fixtures/real.txt"), &changed)[0].rule,
        "protected.changed"
    );
    assert!(Catalogue::bundled().bases["Lament Amulet"][0].unresolved_skills);
}

#[test]
fn foci_resolve_to_known_but_unsupported_bases() {
    let input = r#"Item Class: Foci
Rarity: Magic
Celestial Oracular Focus
--------
Quality: +5% (augmented)
Energy Shield: 75 (augmented)
--------
Requires: Level 61, 86 (unmet) Int
--------
Item Level: 66
--------
{ Prefix Modifier "Celestial" (Tier: 3) — Mana, Energy Shield }
32(27-32)% increased Energy Shield
+24(21-26) to maximum Mana"#;
    let result = &classify(input)[0];
    assert_eq!(result.action, Action::Review);
    assert_eq!(result.rule, "protected.class");
    assert_eq!(
        classify(&input.replace("Foci", "Wands"))[0].rule,
        "protected.base"
    );
}

#[test]
fn copied_boots_count_eligible_tiers_with_underscored_ids() {
    let copied = include_str!("fixtures/copied.txt");
    let items = classify(copied);
    assert_eq!(
        items.iter().map(|i| i.rule).collect::<Vec<_>>(),
        [
            "weapon.low_dps",
            "boots.open_prefix",
            "weapon.low_dps",
            "caster.weak"
        ]
    );
    assert_eq!(items[1].action, Action::Review);
    assert_eq!(items[3].action, Action::Salvage);
    assert_eq!(items[1].stats.open_prefixes, Some(1));
    assert_eq!(items[1].stats.open_suffixes, Some(0));

    let boots = copied.split("\n\n").nth(1).unwrap();
    for name in ["Dauntless", "of the Troll"] {
        let wrong = boots.replace(
            &format!("{name}\" (Tier: 3)"),
            &format!("{name}\" (Tier: 2)"),
        );
        assert_eq!(classify(&wrong)[0].rule, "protected.tier");
    }

    // Of Recuperation is LifeRegeneration8_, the strongest step on boots.
    let top = boots
        .replace("of the Troll\" (Tier: 3)", "of Recuperation\" (Tier: 1)")
        .replace("11.1(9.1-13)", "20(18.1-23)");
    assert_eq!(classify(&top)[0].rule, "boots.open_prefix");
    let mut ambiguous = Catalogue::bundled().clone();
    let duplicate = ambiguous.modifiers["LifeRegeneration8_"].clone();
    ambiguous
        .modifiers
        .insert("LifeRegeneration8__".into(), duplicate);
    assert_eq!(classify_with(boots, &ambiguous)[0].rule, "protected.tier");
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
