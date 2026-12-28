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
fn verified_foci_are_screened_like_armour() {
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
    assert_eq!(result.action, Action::Salvage);
    assert_eq!(result.rule, "value.low");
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
        ["value.low", "boots.open_prefix", "value.low", "value.low"]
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

#[test]
fn fractured_swords_keep_protection_across_jewel_socket_variants() {
    for (sockets, implicit) in [
        ("", "15(15-20)% increased Area of Effect for Attacks"),
        ("Sockets: J\n", "Bejewelled"),
    ] {
        let sword = format!(
            r#"Item Class: Two Hand Swords
Rarity: Magic
Montante of Ire
--------
Physical Damage: 67-100
Critical Hit Chance: 6.50%
Attacks per Second: 1.15
{sockets}Item Level: 80
{{ Implicit Modifier }}
{implicit}
{{ Suffix Modifier "of Ire" (Tier: 6) }}
+11(10-11)% to Critical Damage Bonus"#
        );
        assert_eq!(classify(&sword)[0].action, Action::Vendor);
        let fractured = sword.replace("Suffix Modifier", "Fractured Suffix Modifier");
        let result = &classify(&format!("{fractured}\n--------\nFractured Item"))[0];
        assert_eq!(result.action, Action::Review);
        assert_eq!(result.rule, "protected.special");
    }
}

#[test]
fn variant_must_be_unique_and_match_the_complete_copy() {
    let boots = "Item Class: Boots\nRarity: Normal\nStudded Boots\n--------\nEvasion Rating: 102\nItem Level: 80";
    for (rating, expected) in [
        ("102", Action::Vendor),
        ("186", Action::Vendor),
        ("150", Action::Invalid),
    ] {
        assert_eq!(classify(&boots.replace("102", rating))[0].action, expected);
    }
    assert_eq!(
        classify(&boots.replace("102", "186").replace("80", "40"))[0].action,
        Action::Invalid
    );
    let mut data = Catalogue::bundled().clone();
    data.bases.get_mut("Studded Boots").unwrap().pop();
    assert_eq!(
        classify(&format!("{boots}\nSockets: S S S"))[0].action,
        Action::Review
    );
    assert_eq!(classify_with(boots, &data)[0].rule, "protected.changed");
    let runeforged = boots
        .replace("Studded Boots", "Runeforged Studded Boots")
        .replace("80", "50");
    assert_eq!(classify(&runeforged)[0].rule, "protected.special");
    let fractured = boots.replace("Normal\nStudded Boots", "Magic\nStudded Boots of the Fox");
    assert_eq!(classify(&format!("{fractured}\n{{ Fractured Suffix Modifier \"of the Fox\" (Tier: 6) }}\n+13(13-16) to Dexterity\n--------\nFractured Item"))[0].rule, "protected.special");
    let blade = "Item Class: One Hand Swords\nRarity: Normal\nGolden Blade\n--------\nPhysical Damage: 6-9\nCritical Hit Chance: 5.00%\nItem Level: 80";
    assert_eq!(classify(blade)[0].action, Action::Invalid);
    assert_eq!(
        classify(&format!("{blade}\nAttacks per Second: 1.55"))[0].action,
        Action::Vendor
    );
    let mail = "Item Class: Body Armours\nRarity: Normal\nTournament Mail\n--------\nArmour: 273\nEvasion Rating: 248\nItem Level: 70";
    assert_eq!(classify(mail)[0].action, Action::Invalid);
    for element in ["Fire", "Cold", "Lightning"] {
        let text = format!("{mail}\n{{ Implicit Modifier }}\n+22(20-25)% to {element} Resistance");
        assert_eq!(classify(&text)[0].action, Action::Vendor);
    }
    let sceptre = "Item Class: Sceptres\nRarity: Normal\nShrine Sceptre\n--------\nSpirit: 100\nItem Level: 60\nGrants Skill: Level 13 Purity of Ice";
    assert_eq!(classify(sceptre)[0].action, Action::Vendor);
    assert_eq!(
        classify(&sceptre.replace("Ice", "Water"))[0].action,
        Action::Invalid
    );
}
