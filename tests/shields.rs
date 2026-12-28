use poe2_classifier::{Action, Catalogue, Profile, Rules, classify, classify_using, parse};

const TOWER: &str = r#"Item Class: Tower Shields
Rarity: Rare
Horror Mark
Phalanx Tower Shield
--------
Block chance: 33% (augmented)
Armour: 171
--------
Requires: Level 54, 77 Str
--------
Item Level: 67
--------
Grants Skill: Raise Shield
--------
{ Prefix Modifier "Adamant" (Tier: 1) }
30(25-30)% increased Block chance
{ Prefix Modifier "Rotund" (Tier: 5) — Life }
+112(100-119) to maximum Life
{ Suffix Modifier "of the Lion" (Tier: 5) — Attribute }
+19(17-20) to Strength
{ Suffix Modifier "of the Volcano" (Tier: 3) — Elemental, Fire, Resistance }
+31(31-35)% to Fire Resistance"#;

#[test]
fn augmented_block_and_its_prefix_are_distinct() {
    let item = &parse(TOWER)[0];
    assert_eq!(item.issue, None);
    assert_eq!(item.block_chance, Some(33));
    assert_eq!(item.modifiers[0].stats[0].rolls[0].value, 30.);
    let result = &classify(TOWER)[0];
    assert_eq!(result.action, Action::Review);
    assert_eq!(result.rule, "shield.combination");
    assert_eq!(result.stats.open_prefixes, Some(1));
    assert_eq!(result.stats.open_suffixes, Some(1));
    for detail in ["33% block", "T1", "112 life", "31% fire resistance"] {
        assert!(result.reasons[0].contains(detail), "{result:?}");
    }
}

#[test]
fn top_block_alone_is_not_a_combination() {
    let targe = r#"Item Class: Targes
Rarity: Magic
Adamant Grand Targe
--------
Block chance: 31% (augmented)
Armour: 105
Evasion Rating: 96
Item Level: 66
Grants Skill: Parry
--------
{ Prefix Modifier "Adamant" (Tier: 1) }
26(25-30)% increased Block chance"#;
    assert_eq!(classify(targe)[0].rule, "protected.shield");
    let with_fire = targe.replace("Grand Targe", "Grand Targe of the Volcano")
        + "\n{ Suffix Modifier \"of the Volcano\" (Tier: 3) }\n+35(31-35)% to Fire Resistance";
    let result = &classify(&with_fire)[0];
    assert_eq!(result.rule, "shield.combination");
    assert!(result.reasons[0].contains("35% fire resistance"));
}

#[test]
fn block_with_life_also_reports_a_profile_match() {
    let text = TOWER
        .split("{ Suffix Modifier \"of the Volcano\"")
        .next()
        .unwrap();
    let profile = Profile::parse("[[review]]\nslot='shield'\nminimum={life=112}").unwrap();
    let result = &classify_using(text, Catalogue::bundled(), &Rules::default(), &profile)[0];
    assert_eq!(result.rule, "shield.combination");
    assert!(result.reasons[0].contains("112 life"));
    assert!(result.reasons[1].contains("Profile match"));
}

#[test]
fn shields_with_plain_block_keep_their_base_skill_and_stay_protected() {
    for (class, base, block, defences, skill) in [
        (
            "Bucklers",
            "Array Buckler",
            20,
            "Evasion Rating: 135",
            "Parry",
        ),
        (
            "Targes",
            "Grand Targe",
            25,
            "Armour: 105\nEvasion Rating: 96",
            "Parry",
        ),
        (
            "Crest Shields",
            "Deified Crest Shield",
            25,
            "Armour: 105\nEnergy Shield: 29",
            "Raise Shield",
        ),
    ] {
        let text = format!(
            "Item Class: {class}\nRarity: Magic\n{base} of the Whelpling\n--------\nBlock chance: {block}%\n{defences}\nSockets: S\nItem Level: 67\n--------\nGrants Skill: {skill}\n--------\n{{ Suffix Modifier \"of the Whelpling\" (Tier: 8) }}\n+8(6-10)% to Fire Resistance"
        );
        assert_eq!(parse(&text)[0].block_chance, Some(block));
        let result = &classify(&text)[0];
        assert_eq!(result.action, Action::Review);
        assert_eq!(result.rule, "protected.shield", "{result:?}");
        assert_eq!(result.stats.open_prefixes, Some(1));
    }
}

#[test]
fn block_does_not_bypass_equipment_checks() {
    let ring = include_str!("fixtures/weak-ring.txt");
    let armour = TOWER
        .replace("Armour: 171", "Armour: 222 (augmented)")
        .replace("\"Rotund\" (Tier: 5) — Life", "\"Rhino's\" (Tier: 3)")
        .replace(
            "+112(100-119) to maximum Life",
            "30(27-32)% increased Armour\n+56(41-63) to Stun Threshold",
        );
    assert_eq!(classify(&armour)[0].rule, "shield.combination");
    for (text, rule) in [
        (
            ring.replace("Item Level:", "Block chance: 33%\nItem Level:"),
            "protected.properties",
        ),
        (
            TOWER.replace("Block chance: 33% (augmented)\n", ""),
            "protected.properties",
        ),
        (TOWER.replace("Armour: 171\n", ""), "protected.properties"),
        (armour.replace("222", "223"), "protected.properties"),
        (
            armour.replace("30(27-32)", "30.5(27-32)"),
            "protected.modifier",
        ),
        (
            TOWER.replace("30(25-30)", "29.5(25-30)"),
            "protected.modifier",
        ),
        (TOWER.replace("Raise Shield", "Parry"), "protected.skills"),
        (TOWER.replace("Adamant", "Unknown"), "protected.modifier"),
        (TOWER.replace("Tier: 1", "Tier: 2"), "protected.tier"),
    ] {
        let result = &classify(&text)[0];
        assert_eq!(result.action, Action::Review);
        assert_eq!(result.rule, rule, "{text}");
    }
}

#[test]
fn bad_block_properties_preserve_the_line_number() {
    for value in ["33", "0%", "-2%", "101%", "3.5%", "33% (unknown)"] {
        let text = TOWER.replace("33% (augmented)", value);
        let result = &classify(&text)[0];
        assert_eq!(result.rule, "protected.incomplete");
        assert!(result.reasons[0].contains("line 6"), "{result:?}");
    }
    let duplicate = TOWER.replace("Armour:", "Block chance: 33%\nArmour:");
    assert!(
        parse(&duplicate)[0]
            .issue
            .as_ref()
            .unwrap()
            .starts_with("Duplicate item property on line 7")
    );
}
