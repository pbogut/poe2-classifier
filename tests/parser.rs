use poe2_classifier::{Action, Kind, Roll, classify, parse};

const REAL: &str = include_str!("fixtures/real.txt");

#[test]
fn copied_equipment_handles_unmet_requirements_skills_and_elemental_damage() {
    let items = parse(include_str!("fixtures/copied.txt"));
    let [dagger, boots, spear, wand] = items.as_slice() else {
        panic!("expected four items");
    };
    for item in &items {
        assert_eq!(item.issue, None, "{}", item.name);
    }
    assert_eq!(dagger.critical_chance, Some(18.45));
    assert_eq!(dagger.damage["cold"], (9, 10));
    assert_eq!(dagger.damage["lightning"], (3, 21));
    assert_eq!(dagger.dps(), Some(95.2));
    assert_eq!(boots.defences["Energy Shield"], 160);
    assert_eq!(spear.damage["fire"], (15, 23));
    assert_eq!(spear.dps(), Some(157.6));
    assert_eq!(spear.granted_skill.as_deref(), Some("Spear Throw"));
    assert_eq!(
        wand.granted_skill.as_deref(),
        Some("Level 14 Burning Effigy")
    );
    assert_eq!(wand.base.as_deref(), Some("Searing Wand"));
}

#[test]
fn original_text_preserves_item_lines_only() {
    let first =
        "  Item Class: Rings\r\nRarity: Magic\r\n\r\nTest Ring  \r\n--------\r\nItem Level: 34\r\n";
    let last = "Item Class: Boots\nRarity:\n";
    let input = format!("\u{feff}prose\n{first}\r\n{last}\ntrailing prose\n");
    let items = parse(&input);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].text, first);
    assert_eq!(items[1].text, last);
}

#[test]
fn advanced_batch() {
    let text = format!("Before\n{REAL}\nAfter")
        .replace("--------", "--------\n--------")
        .replace('\n', "\r\n");
    let batch = parse(&text);
    assert_eq!(batch.len(), 2);
    let bow = &batch[0];
    assert_eq!(bow.issue, None);
    assert_eq!(bow.base.as_deref(), Some("Greatbow"));
    assert_eq!(bow.level, Some(65));
    assert_eq!(bow.quality, None);
    assert_eq!(bow.dps(), Some(92.95));
    assert_eq!(bow.count(Kind::Prefix), 1);
    assert_eq!(bow.count(Kind::Suffix), 1);
    assert_eq!(bow.modifiers[1].tier, Some(7));
    assert_eq!(bow.modifiers[1].tags[2], "Lightning");
    let stat = &bow.modifiers[1].stats[0];
    assert_eq!(stat.template, "Adds # to # Lightning Damage");
    assert_eq!(stat.rolls[0].value, 1.);
    assert_eq!(
        stat.rolls[1],
        Roll {
            value: 41.,
            range: Some((36., 52.))
        }
    );
    assert_eq!(batch[1].name, "Temple Tablet");
}

#[test]
fn hybrid_and_rune_affixes() {
    let items = parse(
        "Item Class: Boots
Rarity: Rare
Test Pair
Leatherplate Boots
--------
Quality: +10% (augmented)
Sockets: S S
Item Level: 67
--------
{ Rune Modifier }
+34(31-35)% to Fire Resistance
--------
{ Prefix Modifier \"Hybrid\" (Tier: 2) }
+20 to maximum Life
-2.5(-3.2--1.5) Life per second",
    );
    let item = &items[0];
    assert_eq!(item.issue, None);
    assert_eq!(item.count(Kind::Prefix), 1);
    assert_eq!(item.count(Kind::Suffix), 0);
    assert_eq!(item.modifiers[1].stats.len(), 2);
    assert_eq!(item.modifiers[0].stats[0].rolls[0].value, 34.);
    assert_eq!(item.modifiers[1].stats[1].rolls[0].value, -2.5);
    assert_eq!(item.sockets, Some(2));
    assert_eq!(item.quality, Some(10));
}

#[test]
fn inline_runes_preserve_rolls_and_never_count_as_affixes() {
    let bow = REAL.split("\n\n").next().unwrap();
    let input = bow.replace(
        "Item Level: 65",
        "Sockets: S S\n--------\nItem Level: 65\n--------\n+18% to Fire Resistance (rune)\nRegenerate 0.45% of maximum Life per second (rune)",
    );
    let item = &parse(&input)[0];
    assert_eq!(item.issue, None);
    assert_eq!(item.count(Kind::Rune), 2);
    assert_eq!(item.count(Kind::Prefix), 1);
    assert_eq!(item.count(Kind::Suffix), 1);
    assert_eq!(item.modifiers[0].stats[0].template, "#% to Fire Resistance");
    assert_eq!(item.modifiers[1].stats[0].rolls[0].value, 0.45);
    let result = &classify(&input)[0];
    // Both effects are armour-only, even though the syntax is valid.
    assert_eq!(result.rule, "protected.rune");
    assert_eq!(result.action, Action::Invalid);
    assert_eq!(result.stats.open_prefixes, None);
    let bad = input.replace("+18%", "+18(1-10)%");
    assert_eq!(classify(&bad)[0].rule, "protected.incomplete");

    for boundary in ["--------\n\n", "", "{ Rune Modifier }\n"] {
        let trailing = format!("{bow}\n{boundary}Gain 35 Life per enemy killed (rune)");
        let item = &parse(&trailing)[0];
        assert_eq!(item.count(Kind::Rune), 1);
        assert_eq!(item.modifiers[2].stats.len(), 1);
        assert_eq!(classify(&trailing)[0].rule, "protected.rune");
    }
    let empty = bow.replace(
        "18(17-19)% increased Attack Speed",
        "+75 to maximum Life (rune)",
    );
    assert!(classify(&empty)[0].reasons[0].starts_with("No stats for modifier"));
}

#[test]
fn bow_requirement_is_a_quiver_footer_only() {
    let footer = "Can only be equipped if you are wielding a Bow.";
    let quiver = format!(
        "Item Class: Quivers
Rarity: Magic
Discharging Toxic Quiver
--------
Requires: Level 52
--------
Item Level: 68
--------
{{ Implicit Modifier — Damage, Ailment }}
25(15-25)% increased Magnitude of Poison you inflict
--------
{{ Prefix Modifier \"Discharging\" (Tier: 1) — Damage, Elemental, Lightning, Attack }}
Adds 1(1-3) to 54(48-59) Lightning damage to Attacks
--------
{footer}"
    );
    let result = &classify(&quiver)[0];
    assert_eq!(result.rule, "attack.combination");
    assert_eq!(result.action, Action::Review);
    assert_eq!(result.stats.open_suffixes, Some(1));
    let wrong = quiver.replace("a Bow.", "a Spear.");
    assert_eq!(classify(&wrong)[0].rule, "protected.incomplete");
    let bow = REAL.split("\n\n").next().unwrap();
    let wrong = format!("{bow}\n--------\n\n{footer}");
    assert_eq!(classify(&wrong)[0].rule, "protected.incomplete");
}

#[test]
fn missing_affix_headers_request_an_advanced_copy() {
    let input = "Item Class: Gloves\nRarity: Rare\nWeak Grip\nHardened Bracers\n--------\nItem Level: 70\n--------\n+8 to maximum Life";
    let result = &classify(input)[0];
    assert_eq!(result.action, Action::Invalid);
    assert_eq!(result.rule, "protected.incomplete");
    assert!(result.reasons[0].contains("recopy with advanced modifier descriptions"));
    assert!(result.reasons[0].contains("line 8: \"+8 to maximum Life\""));
    assert_eq!(result.stats.open_prefixes, None);

    let charm = include_str!("fixtures/queued.txt")
        .split("\n\n")
        .next()
        .unwrap()
        .replace(
            "{ Prefix Modifier \"Clinician's\" (Tier: 2) — Charm }\n",
            "",
        );
    let result = &classify(&charm)[0];
    assert_eq!(result.rule, "protected.incomplete");
    assert!(result.reasons[0].contains("recopy with advanced modifier descriptions"));
}

#[test]
fn unidentified_copies_keep_the_visible_base_and_require_review() {
    let shield = "Item Class: Tower Shields
Rarity: Rare
Phalanx Tower Shield
--------
Block chance: 26%
Armour: 171
--------
Requires: 77 Strength
--------
Item Level: 67
--------
Grants Skill: Raise Shield
--------
Unidentified (Tier 3)";
    let armour = "Item Class: Body Armours
Rarity: Magic
Mystic Raiment
--------
Energy Shield: 110
--------
Requires: 78 (unmet) Intelligence
--------
Sockets: S S
--------
Item Level: 66
--------
Unidentified";
    for (input, base) in [(shield, "Phalanx Tower Shield"), (armour, "Mystic Raiment")] {
        let item = &parse(input)[0];
        assert_eq!(item.issue, None);
        assert!(item.unidentified);
        assert_eq!(item.text, input);
        let result = &classify(input)[0];
        assert_eq!(result.base.as_deref(), Some(base));
        assert_eq!(result.action, Action::Review);
        assert_eq!(result.rule, "protected.special");
        assert_eq!(result.stats.open_suffixes, None);
        let corrupted = format!("{input}\n--------\nCorrupted");
        let result = &classify(&corrupted)[0];
        assert_eq!(result.action, Action::Review);
        assert_eq!(result.base.as_deref(), Some(base));
    }
    for invalid in ["Tier 0", "Tier -1", "Tier ?", "Tier 3.5"] {
        assert_eq!(
            classify(&shield.replace("Tier 3", invalid))[0].rule,
            "protected.incomplete"
        );
    }
    let bow = REAL.split("\n\n").next().unwrap();
    assert_eq!(
        classify(&format!("{bow}\n\nUnidentified"))[0].action,
        Action::Review
    );
}

#[test]
fn full_attribute_names_share_limits_and_duplicate_checks() {
    let input = "Item Class: Crossbows\nRarity: Rare\nFlexed Crossbow\n--------\nRequires: 74 Strength, 74 Dex\nItem Level: 67\n--------\nUnidentified";
    assert_eq!(parse(input)[0].issue, None);
    let full = input.replace("74 Dex", "74 (augmented) Dexterity");
    assert_eq!(parse(&full)[0].issue, None);
    for invalid in [
        "74 Str",
        "74 (unmet) Strength",
        "0 Dexterity",
        "1000 Intelligence",
    ] {
        let result = &classify(&input.replace("74 Dex", invalid))[0];
        assert_eq!(result.rule, "protected.incomplete");
        assert!(result.reasons[0].contains("line 5"));
    }
}

#[test]
fn jewel_sockets_cannot_qualify_for_salvage() {
    let sword = r#"Item Class: Two Hand Swords
Rarity: Magic
Twilight Longsword of the Panther
--------
Physical Damage: 48-101
Critical Hit Chance: 5.00%
Attacks per Second: 1.25
--------
Requires: Level 54, 62 Str, 44 Dex
--------
Sockets: J
--------
Item Level: 67
--------
{ Implicit Modifier }
Bejewelled
--------
{ Suffix Modifier "of the Panther" (Tier: 4) — Attribute }
+23(21-24) to Dexterity"#;
    let item = &parse(sword)[0];
    assert_eq!(item.issue, None);
    assert!(item.has_jewel_socket);
    assert_eq!(item.sockets, Some(1));
    assert_eq!(classify(sword)[0].action, Action::Vendor);
    let bow = REAL.split("\n\n").next().unwrap();
    let socketed = bow.replace("Item Level:", "Sockets: S J\nItem Level:");
    assert_eq!(classify(&socketed)[0].action, Action::Invalid);
    assert_eq!(
        classify(&socketed.replace("S J", "S S"))[0].action,
        Action::Salvage
    );
    assert_eq!(
        classify(&socketed.replace("S J", "J X"))[0].rule,
        "protected.incomplete"
    );
}

#[test]
fn fractured_affixes_mark_special_gear_without_hiding_missing_headers() {
    let bow = REAL.split("\n\n").next().unwrap();
    for kind in ["Prefix", "Suffix"] {
        let fractured = bow.replace(
            &format!("{{ {kind} Modifier"),
            &format!("{{ Fractured {kind} Modifier"),
        );
        let copy = format!("{fractured}\n--------\nFractured Item");
        let result = &classify(&copy)[0];
        assert_eq!(result.action, Action::Review);
        assert_eq!(result.rule, "protected.special");
        assert_eq!(result.stats.prefixes, 1);
        assert_eq!(result.stats.suffixes, 1);
    }
    assert_eq!(
        classify(&format!("{bow}\n--------\nFractured Item"))[0].action,
        Action::Invalid
    );
}

#[test]
fn resistance_charms_are_distinct_from_immunity_charms() {
    let ruby = r#"Item Class: Charms
Rarity: Magic
Bright Ruby Charm of the Practitioner
--------
Lasts 4 Seconds
Consumes 16 (augmented) of 40 Charges on use
Currently has 0 Charges
+25% to Fire Resistance
--------
Requires: Level 28
--------
Item Level: 66
--------
{ Implicit Modifier }
Used when you take Fire damage from a Hit
--------
{ Prefix Modifier "Bright" (Tier: 4) — Charm }
Also grants 179(148-200) Guard
{ Suffix Modifier "of the Practitioner" (Tier: 5) }
20(20-18)% reduced Charges per use
--------
Used automatically when condition is met. Can only hold charges while in belt. Refill at Wells or by killing monsters."#;
    let topaz = ruby.replace("Ruby", "Topaz").replace("Fire", "Lightning");
    for text in [ruby, &topaz] {
        let result = &classify(text)[0];
        assert_eq!(result.action, Action::Vendor);
        assert_eq!(result.rule, "charm.weak");
    }
    let guard = ruby
        .replace("Bright", "Vibrant")
        .replace("Tier: 4", "Tier: 3")
        .replace("179(148-200)", "205(205-260)");
    assert_eq!(classify(&guard)[0].rule, "charm.performance");
    let extra = topaz
        .replace("of the Practitioner", "of the Abundant")
        .replace("Tier: 5", "Tier: 2")
        .replace("16 (augmented) of 40", "20 of 64 (augmented)")
        .replace(
            "20(20-18)% reduced Charges per use",
            "61(55-62)% increased maximum Charges",
        );
    assert_eq!(classify(&extra)[0].rule, "charm.performance");
    for bad in [
        extra.replace("64 (augmented)", "63 (augmented)"),
        guard.replace("+25%", "+24%"),
        guard.replace("Fire Resistance", "Cold Resistance"),
    ] {
        assert_eq!(classify(&bad)[0].action, Action::Invalid);
    }
    for invalid in [
        "25% to Fire",
        "+25% to Stun",
        "+0% to Fire",
        "+101% to Fire",
        "+25% to Fire Resistance\n+25% to Cold",
    ] {
        let result = &classify(&ruby.replace("+25% to Fire", invalid))[0];
        assert_eq!(result.rule, "protected.incomplete");
        assert!(result.reasons[0].starts_with("Invalid or duplicate charm effect"));
    }
    let immunity = include_str!("fixtures/queued.txt")
        .split("\n\n")
        .next()
        .unwrap();
    let mixed = format!("{immunity}\n\n+25% to Fire Resistance");
    assert_eq!(classify(&mixed)[0].rule, "protected.incomplete");
    let swapped = immunity.replace("Grants Immunity to Bleeding", "+25% to Fire Resistance");
    assert_eq!(classify(&swapped)[0].action, Action::Invalid);
}

#[test]
fn spirit_is_a_sceptre_property_only() {
    let sceptre = r#"Item Class: Sceptres
Rarity: Magic
Razor-sharp Wrath Sceptre
--------
Spirit: 100
--------
Requires: Level 49, 87 (unmet) Int
--------
Item Level: 68
--------
Grants Skill: Level 15 Fulmination
--------
{ Prefix Modifier "Razor-sharp" (Tier: 3) — Damage, Physical, Attack }
Allies in your Presence deal 7(7-11) to 16(14-20) added Attack Physical Damage"#;
    let item = &parse(sceptre)[0];
    assert_eq!(item.issue, None);
    assert_eq!(item.spirit, Some(100));
    let result = &classify(sceptre)[0];
    assert_eq!(result.rule, "value.low");
    assert_eq!(result.action, Action::Vendor);
    for property in ["", "Spirit: 101"] {
        let bad = sceptre.replace("Spirit: 100", property);
        assert_eq!(classify(&bad)[0].action, Action::Invalid);
        assert_eq!(
            classify(&format!("{bad}\n--------\nCorrupted"))[0].action,
            Action::Invalid
        );
    }
    for invalid in ["0", "-1", "100%", "1.5", "100\nSpirit: 100"] {
        let input = sceptre.replace("Spirit: 100", &format!("Spirit: {invalid}"));
        assert_eq!(classify(&input)[0].rule, "protected.incomplete");
    }
    let bow = REAL.replace("Item Level: 65", "Spirit: 100\nItem Level: 65");
    assert_eq!(classify(&bow)[0].rule, "protected.incomplete");
}

#[test]
fn waystones_and_support_gems_are_kept_out_of_equipment_checks() {
    let input = r#"Item Class: Waystones
Rarity: Rare
Cursed Solitude
Waystone (Tier 8)
--------
Monster Level: 72
Revives Available: 0 (augmented)
Item Rarity: +40% (augmented)
Pack Size: +7% (augmented)
Monster Rarity: +36% (augmented)
Monster Effectiveness: +16% (augmented)
Waystone Drop Chance: +100% (augmented)
--------
Item Level: 73
--------
{ Suffix Modifier "of Smothering" (Tier: 1) }
Players have 32(35-30)% less Recovery Rate of Life and Energy Shield
--------
Can be used in a Map Device, allowing you to enter a Map. Waystones can only be used once.
--------
Corrupted
Item Class: Support Gems
Rarity: Gem
Oisín's Oath
--------
Support, Lineage
Category: Mana Leech
--------
Support Requirements: +5 Int"#;
    let items = parse(input);
    assert_eq!(items[0].issue, None);
    assert_eq!(items[0].level, Some(73));
    assert_eq!(items[0].count(Kind::Suffix), 1);
    assert_eq!(items[1].issue, None);
    assert_eq!(items[1].name, "Oisín's Oath");
    for result in classify(input) {
        assert_eq!(result.action, Action::Review);
        assert_eq!(result.rule, "protected.class");
        assert_eq!(result.stats.open_suffixes, None);
    }
    let bow = REAL.replace("Item Level: 65", "Monster Level: 72\nItem Level: 65");
    assert_eq!(classify(&bow)[0].action, Action::Invalid);
}

#[test]
fn malformed_fields_do_not_disappear() {
    for (from, to) in [
        ("Item Level: 65", ""),
        ("1.30", "1.3085"),
        ("41(36-52)", "53(36-52)"),
        ("33-68", "68-33"),
        ("Tier: 7", "Tier: ?"),
        ("Quality\n", "Quality\n--------\nCorrupted\n"),
    ] {
        assert!(parse(&REAL.replace(from, to))[0].issue.is_some(), "{to}");
    }
    assert!(parse("hello world").is_empty());
    let bad = parse(&REAL.replace("41(36-52)", "53(36-52)"));
    assert_eq!(bad[0].base.as_deref(), Some("Greatbow"));
    assert_eq!(bad[0].count(Kind::Suffix), 1);
}

#[test]
fn diagnostics_distinguish_missing_fields_and_bad_modifiers() {
    let missing = poe2_classifier::classify("Item Class: Boots\nRarity:");
    assert_eq!(missing[0].rule, "protected.rarity");
    assert_eq!(
        missing[0].reasons[0],
        r#"Expected Rarity on line 2: "Rarity:""#
    );
    for (from, to, reason) in [
        ("Item Level: 65", "", "Missing Item Level"),
        (
            "Tier: 7",
            "Tier: ?",
            "Unrecognised modifier header on line 18",
        ),
        (
            "41(36-52)",
            "53(36-52)",
            "Invalid modifier roll or range on line 19",
        ),
        (
            "Item Level: 65",
            "Item Level: 65\nItem Level: 66",
            "Duplicate item property on line 13",
        ),
        (
            "Adds 1(1-2) to 41(36-52) Lightning Damage",
            "",
            "No stats for modifier on line 18",
        ),
    ] {
        let items = parse(&REAL.replace(from, to));
        let issue = items[0].issue.as_deref().unwrap();
        assert!(issue.starts_with(reason), "{issue}");
    }
}

#[test]
fn orphaned_stats_after_blank_lines_stay_with_the_item() {
    let spear = include_str!("fixtures/copied.txt")
        .split("\n\n")
        .nth(2)
        .unwrap();
    let before_suffix = spear
        .split("{ Suffix Modifier \"of Glory\"")
        .next()
        .unwrap()
        .replace("Item Level: 67", "Item Level: 80");
    // Four complete weak affixes alone cannot tell us a suffix is missing.
    assert_eq!(
        poe2_classifier::classify(&before_suffix)[0].action,
        poe2_classifier::Action::Disenchant
    );
    for stat in [
        "Gain 80(69-84) Life per enemy killed",
        "Gain 80 Life per enemy killed",
        "Unexpected effect 12(10-15)",
        "Unexpected effect 16(10-15)",
    ] {
        let text = format!("{before_suffix}\n{stat}\n\nIs this worth 2 ex?");
        assert_eq!(
            poe2_classifier::classify(&text)[0].action,
            poe2_classifier::Action::Invalid,
            "{stat}"
        );
    }
}

#[test]
fn blank_lines_and_surrounding_text() {
    let bow = REAL.split("\n\n").next().unwrap();
    assert_eq!(
        poe2_classifier::classify(&format!("{bow}\n\nIs this worth ２ ex?"))[0].action,
        poe2_classifier::Action::Vendor
    );
    let text = format!(
        "intro\n{}\n\nIs this worth 2 ex?\nNote: I paid 2 ex.",
        bow.replace("--------", "\n--------\n")
    );
    let parsed = parse(&text);
    assert_eq!(parsed[0].issue, None);
    assert_eq!(parsed[0].modifiers[2].stats.len(), 1);
    let special = format!("{bow}\n\n--------\nCorrupted");
    let item = &parse(&special)[0];
    assert_eq!(item.issue, None);
    assert!(item.corrupted);
    let result = &classify(&special)[0];
    assert_eq!(result.action, Action::Review);
    assert_eq!(result.rule, "protected.special");
    assert_eq!(result.stats.open_suffixes, None);
    for bad in [
        special.replace("Item Level: 65", "Item Level: 0"),
        format!("{special}\n--------\nCorrupted"),
    ] {
        assert_eq!(classify(&bad)[0].action, Action::Invalid);
    }
    let ring = include_str!("fixtures/queued.txt")
        .trim()
        .split("\n\n")
        .nth(2)
        .unwrap();
    let input = format!("{ring}\n\nCurrently has one open suffix. Worth crafting?");
    assert_eq!(
        poe2_classifier::classify(&input)[0].action,
        poe2_classifier::Action::Vendor
    );
}
