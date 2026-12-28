mod legacy;
use legacy::{DEFAULTS, classify, classify_with};
use poe2_classifier::{Action, Catalogue, Classification, Profile, Rules, classify_using};

const REAL: &str = include_str!("fixtures/real.txt");
const RING: &str = include_str!("fixtures/weak-ring.txt");
const GLOVES: &str = include_str!("fixtures/weak-gloves.txt");
const PROFILE: &str = include_str!("../examples/profile.toml");
const ARMOUR: &str = include_str!("fixtures/armour.txt");

fn one(text: &str) -> Classification {
    let mut batch = classify(text);
    assert_eq!(batch.len(), 1);
    batch.remove(0)
}

#[test]
fn isolated_rolls_preserve_useful_combinations_and_profile_matches() {
    let items = classify(ARMOUR);
    for (item, name, reason) in [
        (&items[0], "Pain Halo", "74% increased Armour"),
        (&items[1], "Apocalypse Paw", "Lightning damage to Attacks"),
    ] {
        assert_eq!(item.name, name);
        assert_eq!(item.action, Action::Review);
        assert!(item.reasons[0].contains(reason), "{item:?}");
    }
    for item in &items[2..] {
        assert_eq!(item.action, Action::Disenchant, "{item:?}");
        assert_eq!(item.rule, "armour.isolated");
    }
    let profile = Profile::parse("[[review]]\nslot='gloves'\nminimum={life=78}").unwrap();
    let items = classify_using(ARMOUR, Catalogue::bundled(), &Rules::default(), &profile);
    assert_eq!(items[2].name, "Spirit Hand");
    assert_eq!(items[2].rule, "profile.match");
    assert_eq!(items[3].action, Action::Disenchant);
}

#[test]
fn isolated_rolls_require_other_weak_stats_and_consistent_properties() {
    let gloves = ARMOUR.split("\n\n").nth(2).unwrap();
    let boots = ARMOUR
        .split("\n\n")
        .last()
        .unwrap()
        .replace("+124(", "+129(")
        .replace("+13(", "+15(");
    assert_eq!(one(&boots).action, Action::Disenchant);
    assert_eq!(
        one(&boots.replace("Armour:", "Sockets: S\nArmour:")).action,
        Action::Salvage
    );
    for changed in [
        boots.replace("+129(", "+130("),
        boots.replace("+19(", "+20("),
        boots.replace("+37(", "+40("),
        boots.replace("Evasion Rating: 35", "Evasion Rating: 36"),
        boots.replace("of Stone Skin", "Unknown"),
        gloves.replace("8.59(", "8.591("),
        gloves.replace("9.6(", "10("),
    ] {
        assert_eq!(one(&changed).action, Action::Review, "{changed}");
    }
    for text in [
        DEFAULTS.replace("allow_utility_rolls = true", "allow_utility_rolls = false"),
        DEFAULTS
            .split("[disposal.isolated]")
            .next()
            .unwrap()
            .to_string(),
    ] {
        let rules = Rules::parse(&text).unwrap();
        assert_eq!(
            classify_using(gloves, Catalogue::bundled(), &rules, &Profile::default())[0].action,
            Action::Review
        );
    }
}

fn boots(modifiers: &str) -> Classification {
    one(&format!(
        "Item Class: Boots\nRarity: Rare\nTest Pair\nLeatherplate Boots\n--------\nItem Level: 65\n--------\n{modifiers}"
    ))
}

const SPEED: &str = "{ Prefix Modifier \"Gazelle's\" (Tier: 3) }\n25% increased Movement Speed";
const LIFE: &str = "{ Prefix Modifier \"Hale\" (Tier: 9) }\n+16 to maximum Life";
const FIRE: &str = "{ Suffix Modifier \"of the Drake\" (Tier: 6) }\n+20% to Fire Resistance";
const COLD: &str = "{ Suffix Modifier \"of the Narwhal\" (Tier: 6) }\n+20% to Cold Resistance";

#[test]
fn supplied_regressions_and_independent_batches() {
    let items = classify(REAL);
    assert_eq!(items[0].action, Action::Vendor);
    assert_eq!(items[0].stats.open_prefixes, Some(0));
    assert_eq!(items[0].stats.open_suffixes, Some(0));
    assert_eq!(items[0].stats.dps, Some(92.95));
    assert_eq!(items[1].action, Action::Review);
    assert_eq!(items[1].stats.open_prefixes, None);
    assert_eq!(items[1].rule, "protected.tablet");
    let renamed = REAL
        .replace("Crackling", "Humming")
        .replace("Tier: 7", "Tier: 10")
        .replace("1(1-2) to 41(36-52)", "1 to 5(4-6)")
        .replace("1-41", "1-5");
    assert_eq!(classify(&renamed)[0].action, Action::Vendor);
    assert_eq!(classify(&format!("{REAL}\n{REAL}")).len(), 4);
}

#[test]
fn truncated_examples_cannot_trigger_disposal() {
    for text in [
        REAL.split("\n\n").next().unwrap(),
        RING.trim(),
        GLOVES.trim(),
    ] {
        let mut batch = String::new();
        for (i, _) in text
            .char_indices()
            .filter(|(i, _)| *i >= "Item Class:".len())
        {
            batch.push_str(&text[..i]);
            batch.push_str("\n\n");
        }
        assert!(
            classify(&batch)
                .iter()
                .all(|result| result.action == Action::Review)
        );
    }
}

#[test]
fn low_rolls_and_salvage_precedence() {
    let rare = one(GLOVES);
    assert_eq!(rare.action, Action::Disenchant, "{rare:?}");
    assert_eq!(rare.stats.open_prefixes, Some(1));
    for (property, defence) in [("Sockets: S", "136"), ("Quality: +5% (augmented)", "143")] {
        let text = GLOVES
            .replace("Item Level:", &format!("{property}\nItem Level:"))
            .replace("136", defence);
        assert_eq!(one(&text).action, Action::Salvage);
        assert_eq!(
            one(&text.replace("Bracers", "Mystery")).action,
            Action::Review
        );
    }
    let magic = "{ Prefix Modifier \"Hale\" (Tier: 9) }\n+16 to maximum Life\n{ Suffix Modifier \"of the Whelpling\" (Tier: 8) }\n+8% to Fire Resistance";
    let text = format!(
        "Item Class: Boots\nRarity: Magic\nHale Leatherplate Boots of the Whelpling\n--------\nEvasion Rating: 186\nItem Level: 67\n--------\n{magic}"
    );
    assert_eq!(one(&text).action, Action::Vendor);
    assert_eq!(
        one(&text.replace("Evasion Rating: 186\n", "")).action,
        Action::Review
    );
    assert_eq!(
        one(&text.replace("Hale ", "").replace(&format!("{LIFE}\n"), "")).action,
        Action::Vendor
    );
}

#[test]
fn charms_require_verified_trigger_rolls_and_charge_cost() {
    let charm = include_str!("fixtures/queued.txt")
        .split("\n\n")
        .next()
        .unwrap();
    let result = one(charm);
    assert_eq!(result.action, Action::Vendor, "{result:?}");
    assert_eq!(result.rule, "charm.weak");
    for property in [
        "Lasts 25 Seconds",
        "Consumes 30 of 40 Charges on use",
        "Currently has 80 Charges",
        "Grants Immunity to Shock",
        "Used when you become Frozen",
    ] {
        assert_eq!(
            one(&format!("{charm}\n\n{property}")).action,
            Action::Review,
            "{property}"
        );
    }
    for (from, to) in [
        ("3.90", "4.00"),
        ("3.90 (augmented) Seconds", "3.90 (augmented) Second"),
        ("25 (augmented)", "20 (augmented)"),
        ("of 40", "of 60"),
        ("has 0", "has 50"),
        ("Currently has 0 Charges", ""),
        ("start Bleeding", "start Burning"),
        ("Immunity to Bleeding", "Immunity to Stun"),
        ("15(17-15)", "14(17-15)"),
        ("15(17-15)", "15.5(17-15)"),
        ("Item Level:", "Corrupted\nItem Level:"),
        ("Tier: 6", "Tier: 1"),
        ("Magic", "Unique"),
    ] {
        assert_eq!(one(&charm.replace(from, to)).action, Action::Review, "{to}");
    }
    let better = charm
        .replace("of the Apprentice", "of the Brewer")
        .replace("Tier: 6", "Tier: 2")
        .replace("15(17-15)", "28(29-27)")
        .replace("25 (augmented)", "21 (augmented)");
    assert_eq!(one(&better).rule, "protected.charm");
    let open = charm
        .split("{ Suffix")
        .next()
        .unwrap()
        .replace(" of the Apprentice", "")
        .replace("25 (augmented)", "30");
    assert_eq!(one(&open).rule, "protected.charm");
    let weaker = open
        .replace("Clinician's", "Analyst's")
        .replace("Tier: 2", "Tier: 4")
        .replace("31(31-35)", "25(21-25)")
        .replace("3.90", "3.70");
    assert_eq!(one(&weaker).action, Action::Vendor);
    let stronger = weaker
        .replace("Analyst's", "Examiner's")
        .replace("Tier: 4", "Tier: 3")
        .replace("25(21-25)", "26(26-30)");
    assert_eq!(one(&stronger).rule, "protected.charm");
    let thawing = charm
        .replace("Staunching", "Thawing")
        .replace("Bleeding", "Freeze")
        .replace("start Freeze", "become Frozen")
        .replace("25 (augmented)", "34 (augmented)");
    assert_eq!(one(&thawing).action, Action::Vendor);
    let ring = include_str!("fixtures/queued.txt")
        .split("\n\n")
        .nth(2)
        .unwrap();
    let suffix = charm
        .lines()
        .skip_while(|line| !line.contains("Suffix Modifier"))
        .take(2)
        .collect::<Vec<_>>()
        .join("\n");
    let forged = format!(
        "{}\n{suffix}",
        ring.replace("Lazuli Ring", "Lazuli Ring of the Apprentice")
    );
    assert_eq!(one(&forged).rule, "protected.modifier");
}

#[test]
fn duration_protections_and_changed_charm_data_win() {
    let error = Profile::parse("[[review]]\nslot='ring'\nminimum={charm_duration_percent=31}");
    assert!(matches!(error, Err(message) if message.contains("only for charms")));
    let charm = include_str!("fixtures/queued.txt")
        .split("\n\n")
        .next()
        .unwrap();
    let data = Catalogue::bundled();
    let profile =
        Profile::parse("[[review]]\nslot='charm'\nminimum={charm_duration_percent=31}").unwrap();
    assert_eq!(
        classify_using(charm, data, &Rules::default(), &profile)[0].rule,
        "profile.match"
    );
    for limit in ["", "max_charm_duration_percent = 30"] {
        let strict =
            Rules::parse(&DEFAULTS.replace("max_charm_duration_percent = 35", limit)).unwrap();
        assert_eq!(
            classify_using(charm, data, &strict, &Profile::default())[0].action,
            Action::Review
        );
    }
    let mut changed = data.clone();
    changed.bases.get_mut("Staunching Charm").unwrap()[0]
        .properties
        .charges_per_use = Some(25);
    assert_eq!(classify_with(charm, &changed)[0].rule, "protected.changed");
    let extra = charm
        .replace("Staunching", "Antidote")
        .replace("Bleeding", "Poison")
        .replace("start Poison", "become Poisoned")
        .replace("of the Apprentice", "of the Bountiful")
        .replace("25 (augmented) of 40", "20 of 60 (augmented)")
        .replace("Tier: 6", "Tier: 3")
        .replace(
            "15(17-15)% reduced Charges per use",
            "50(47-54)% increased maximum Charges",
        );
    assert_eq!(one(&extra).rule, "protected.charm");
}

#[test]
fn malformed_implicit_rolls_and_headers_stay_in_review() {
    let ring = include_str!("fixtures/queued.txt")
        .split("\n\n")
        .nth(2)
        .unwrap();
    for (from, to) in [
        ("+23(", "+23.5("),
        ("Implicit Modifier", "Implicit Modifier \"Unknown\""),
        ("Implicit Modifier", "Implicit Modifier (Tier: 1)"),
    ] {
        assert_eq!(one(&ring.replace(from, to)).rule, "protected.modifier");
    }
}

#[test]
fn defence_totals_round_half_points_up_once() {
    let cuirass = "Item Class: Body Armours
Rarity: Magic
Reinforced Chieftain Cuirass
--------
Armour: 449
Item Level: 80
--------
{ Prefix Modifier \"Reinforced\" (Tier: 8) }
15(15-26)% increased Armour";
    assert_eq!(one(cuirass).action, Action::Vendor);
    assert_eq!(
        one(&cuirass.replace("449", "448")).rule,
        "protected.properties"
    );
    let gloves = "Item Class: Gloves
Rarity: Magic
Shadowy Linen Wraps
--------
Quality: +16% (augmented)
Evasion Rating: 33
Energy Shield: 15
Item Level: 67
--------
{ Prefix Modifier \"Shadowy\" (Tier: 7) }
25(15-26)% increased Evasion and Energy Shield";
    assert_eq!(one(gloves).action, Action::Salvage);
    assert_eq!(
        one(&gloves.replace(": 15", ": 14")).rule,
        "protected.properties"
    );
}

#[test]
fn low_level_magic_still_needs_verified_weak_rolls() {
    let copies = include_str!("fixtures/levels.txt");
    let results = classify(copies);
    assert_eq!(
        results.iter().map(|r| r.rule).collect::<Vec<_>>(),
        [
            "armour.weak",
            "protected.implicit",
            "protected.implicit", // Medallion Trap has 12% critical chance before any rolls.
            "general.combination",
            "weapon.low_dps",
            "review.unmatched",
        ]
    );
    assert_eq!(results[0].action, Action::Vendor);
    for (index, attr) in [(2, "Dex"), (3, "Dex"), (5, "Int")] {
        let item = copies.split("\n\n").nth(index).unwrap();
        let attr = format!("(augmented) {attr}");
        assert_eq!(
            one(&item.replace(&attr, "(augmented) ???")).rule,
            "protected.incomplete"
        );
    }
    assert!(
        results[0]
            .reasons
            .iter()
            .any(|r| r.contains("103 Evasion Rating") && r.contains("T7, T7"))
    );
    let cap = copies.split("\n\n").next().unwrap();
    for (from, to) in [
        ("Level: 13", "Level: 9"),
        ("Level: 13", "Level: 255"),
        ("17 Dex", "17 (augmented) Dex (augmented)"),
        ("103 (augmented)", "102 (augmented)"),
        ("+45(", "+47("),
        ("Tier: 7", "Tier: 6"),
        ("Item Level:", "Mirrored\nItem Level:"),
    ] {
        assert_eq!(one(&cap.replace(from, to)).action, Action::Review, "{to}");
    }
    let profile = Profile::parse("[[review]]\nslot='helmet'\nminimum={evasion=103}").unwrap();
    assert_eq!(
        classify_using(cap, Catalogue::bundled(), &Rules::default(), &profile)[0].rule,
        "profile.match"
    );
}

#[test]
fn item_level_checks_eligibility_instead_of_setting_a_disposal_window() {
    let cap = include_str!("fixtures/levels.txt")
        .split("\n\n")
        .next()
        .unwrap();
    let bow = REAL.split("\n\n").next().unwrap();
    for level in [64, 65, 70, 71, 82] {
        assert_eq!(
            one(&cap.replace("Level: 13", &format!("Level: {level}"))).action,
            Action::Vendor
        );
        assert_eq!(
            one(&RING.replace("Level: 66", &format!("Level: {level}"))).action,
            Action::Disenchant
        );
        assert_eq!(
            one(&bow.replace("Level: 65", &format!("Level: {level}"))).action,
            Action::Vendor
        );
    }
    assert_eq!(
        one(&RING.replace("Level: 66", "Level: 1")).rule,
        "protected.modifier"
    );
    let endgame = cap
        .replace("Level: 13", "Level: 82")
        .replace("Felt Cap", "Freebooter Cap")
        .replace("103", "385");
    assert_eq!(one(&endgame).rule, "general.crafting_base");
    let custom =
        Rules::parse(&DEFAULTS.replace("[general]", "[general]\ncrafting_bases=['Felt Cap']"))
            .unwrap();
    assert_eq!(
        classify_using(cap, Catalogue::bundled(), &custom, &Profile::default())[0].rule,
        "general.crafting_base"
    );
    assert!(
        Rules::parse(&DEFAULTS.replace("[general]", "[general]\ncrafting_bases=['Flet Cap']"))
            .is_err()
    );
}

#[test]
fn ordinary_magic_gear_can_have_one_verified_roll() {
    let queued = include_str!("fixtures/queued.txt");
    let items = classify(queued);
    assert_eq!(items[1].rule, "protected.jewel");
    assert_eq!(items[2].action, Action::Vendor, "{:?}", items[2]);
    let ring = queued.split("\n\n").nth(2).unwrap();
    for bad in [
        ring.replace(
            "Smouldering Lazuli Ring",
            "Smouldering Lazuli Ring of Victory",
        ),
        ring.replace("Tier: 8", "Tier: 7"),
        ring.replace("4(3-5)", "7(3-5)"),
        ring.replace("Item Level:", "Mirrored\nItem Level:"),
    ] {
        assert_eq!(one(&bad).action, Action::Review);
    }
    let profile = Profile::parse("[[review]]\nslot='ring'\nminimum={mana=23}").unwrap();
    assert_eq!(
        classify_using(ring, Catalogue::bundled(), &Rules::default(), &profile)[0].rule,
        "profile.match"
    );
    let boots = "Item Class: Boots\nRarity: Magic\nBronze Greaves of the Whelpling\n--------\nArmour: 74\nItem Level: 67\n--------\n{ Suffix Modifier \"of the Whelpling\" (Tier: 8) }\n+8% to Fire Resistance";
    assert_eq!(one(boots).action, Action::Vendor);
    assert_eq!(one(&boots.replace("74", "73")).action, Action::Review);
    let unusual = boots.replace("Bronze Greaves", "Grand Cuisses").replace(
        "Armour: 74",
        "Armour: 89\nEvasion Rating: 81\nEnergy Shield: 25",
    );
    assert_eq!(one(&unusual).rule, "protected.special");
    assert_eq!(
        one(&boots.replace("Bronze", "Runeforged Bronze")).action,
        Action::Review
    );
}

#[test]
fn hybrid_defences_check_both_ratings_and_count_for_profiles() {
    let profile =
        Profile::parse("[[review]]\nslot='gloves'\nminimum={evasion_percent=20}").unwrap();
    for (class, name, tier, effect, first, second) in [
        (
            "Gloves",
            "Shadowy Linen Wraps",
            7,
            "Evasion and Energy Shield",
            "Evasion Rating: 28",
            "Energy Shield: 12",
        ),
        (
            "Body Armours",
            "Infixed Shaman Mantle",
            8,
            "Armour and Energy Shield",
            "Armour: 155",
            "Energy Shield: 49",
        ),
        (
            "Boots",
            "Scrapper's Braced Sabatons",
            7,
            "Armour and Evasion",
            "Armour: 49",
            "Evasion Rating: 42",
        ),
    ] {
        let prefix = name.split_once(' ').unwrap().0;
        let item = format!(
            "Item Class: {class}\nRarity: Magic\n{name}\n--------\n{first}\n{second}\nItem Level: 67\n--------\n{{ Prefix Modifier \"{prefix}\" (Tier: {tier}) }}\n20(15-26)% increased {effect}"
        );
        assert_eq!(one(&item).action, Action::Vendor, "{name}");
        for rating in [first, second] {
            assert_eq!(one(&item.replace(rating, "")).rule, "protected.properties");
            assert_eq!(
                one(&item.replace(rating, &format!("{rating}0"))).rule,
                "protected.properties"
            );
        }
        if class == "Gloves" {
            assert_eq!(
                classify_using(&item, Catalogue::bundled(), &Rules::default(), &profile)[0].rule,
                "profile.match"
            );
        }
    }
}

#[test]
fn local_defence_bonuses_are_capped_in_total() {
    let stacked = GLOVES
        .replace("Beryl\" (Tier: 9)", "Shade's\" (Tier: 7)")
        .replace(
            "+12(10-14) to maximum Mana",
            "21(15-26)% increased Evasion Rating",
        )
        .replace("136", "162");
    assert_eq!(one(&stacked).rule, "armour.defences");
    let boundary = stacked.replace("21(", "20(").replace("162", "161");
    assert_eq!(one(&boundary).action, Action::Disenchant);
}

#[test]
fn only_one_moderate_secondary_roll_can_pass() {
    let gear = GLOVES
        .replace("of the Mongoose\" (Tier: 9)", "of the Leopard\" (Tier: 4)")
        .replace("+6(5-8) to Dexterity", "+25(25-27) to Dexterity");
    let result = one(&gear);
    assert_eq!(result.action, Action::Disenchant, "{result:?}");
    let strict = Rules::parse(&DEFAULTS.replace(
        "allow_moderate_secondary = true",
        "allow_moderate_secondary = false",
    ))
    .unwrap();
    assert_eq!(
        classify_using(&gear, Catalogue::bundled(), &strict, &Profile::default())[0].action,
        Action::Review
    );
    let pair = gear
        .replace("Beryl\" (Tier: 9)", "Steady\" (Tier: 4)")
        .replace(
            "+12(10-14) to maximum Mana",
            "+190(168-236) to Accuracy Rating",
        );
    assert_eq!(one(&pair).rule, "review.unmatched");
}

#[test]
fn reductions_accept_descending_ranges_but_check_the_actual_roll() {
    for (name, effect) in [
        ("of the Panacea", "Poison Duration on you"),
        ("of Assuaging", "Duration of Bleeding on You"),
    ] {
        let body = format!(
            "Item Class: Body Armours
Rarity: Rare
Test Armour
Chieftain Cuirass
--------
Armour: 390
Item Level: 66
--------
{{ Prefix Modifier \"Hale\" (Tier: 13) }}
+16 to maximum Life
{{ Suffix Modifier \"of the Whelpling\" (Tier: 8) }}
+8% to Fire Resistance
{{ Suffix Modifier \"of the Seal\" (Tier: 8) }}
+7% to Cold Resistance
{{ Suffix Modifier \"{name}\" (Tier: 2) }}
53(55-51)% reduced {effect}"
        );
        let result = one(&body);
        assert_eq!(result.action, Action::Disenchant, "{result:?}");
        assert_eq!(
            one(&body.replace("53(", "56(")).rule,
            "protected.incomplete"
        );
        assert_eq!(
            one(&body.replace("55-51", "55-50")).rule,
            "protected.modifier"
        );
    }
}

#[test]
fn personal_protections_and_preferences() {
    let ring = one(RING);
    assert_eq!(ring.action, Action::Disenchant, "{ring:?}");
    let data = Catalogue::bundled();
    let p = Profile::parse(PROFILE).unwrap();
    let r = Rules::default();
    let personal = classify_using(RING, data, &r, &p);
    assert_eq!(personal[0].rule, "profile.match");
    assert_eq!(personal[0].action, Action::Review);
    assert_eq!(
        classify_using(&RING.replace("+17(", "+16("), data, &r, &p)[0].action,
        Action::Disenchant
    );
    let custom = Rules::parse(
        &DEFAULTS
            .replace("DISENCHANT", "VENDOR")
            .replace("true", "false"),
    )
    .unwrap();
    let socketed = GLOVES.replace("Item Level", "Sockets: S\nItem Level");
    assert_eq!(
        classify_using(&socketed, data, &custom, &p)[0].action,
        Action::Vendor
    );
    let strict =
        Rules::parse(&DEFAULTS.replace("max_attack_dps = 100", "max_attack_dps = 92")).unwrap();
    assert_eq!(
        classify_using(REAL, data, &strict, &p)[0].action,
        Action::Review
    );
    assert!(Profile::parse(&PROFILE.replace("life =", "liffe =")).is_err());
    assert!(Profile::parse("").is_err());
    assert!(Rules::parse(&DEFAULTS.replace("pair_tier = 2", "pair_tier = 4")).is_err());
}

#[test]
fn boot_thresholds() {
    let speed = SPEED
        .replace("Gazelle", "Cheetah")
        .replace("25%", "30%")
        .replace("Tier: 3", "Tier: 2");
    assert_eq!(
        boots(&format!("{speed}\n{FIRE}\n{LIFE}")).rule,
        "boots.speed"
    );
    let pair = format!("{SPEED}\n{FIRE}\n{COLD}");
    assert_eq!(boots(&pair).rule, "boots.combination");
    assert_ne!(
        boots(&pair.replace("20% to Cold", "19% to Cold")).rule,
        "boots.combination"
    );
    let life =
        format!("{SPEED}\n{FIRE}\n{{ Prefix Modifier \"Robust\" (Tier: 4) }}\n+80 to maximum Life");
    assert_eq!(boots(&life).rule, "boots.combination");
    assert_ne!(
        boots(
            &life
                .replace("Robust", "Stout")
                .replace("80", "79")
                .replace("Tier: 4", "Tier: 5")
        )
        .rule,
        "boots.combination"
    );
    let high = "{ Prefix Modifier \"Virile\" (Tier: 2) }\n+120 to maximum Life\n{ Suffix Modifier \"of the Kiln\" (Tier: 5) }\n+25% to Fire Resistance\n{ Suffix Modifier \"of the Yeti\" (Tier: 5) }\n+25% to Cold Resistance";
    assert_eq!(boots(high).rule, "boots.life_resistance");
    assert_ne!(
        boots(&high.replace("25% to Cold", "24% to Cold")).rule,
        "boots.life_resistance"
    );
}

#[test]
fn resistance_needs_a_free_prefix_for_movement() {
    let res = "{ Suffix Modifier \"of the Kiln\" (Tier: 5) }\n+25% to Fire Resistance\n{ Suffix Modifier \"of the Yeti\" (Tier: 5) }\n+25% to Cold Resistance\n{ Suffix Modifier \"of the Thunderhead\" (Tier: 5) }\n+25% to Lightning Resistance";
    let open =
        format!("{LIFE}\n{{ Prefix Modifier \"Agile\" (Tier: 7) }}\n+12 to Evasion Rating\n{res}");
    let blocked = format!("{open}\n{{ Prefix Modifier \"Beryl\" (Tier: 9) }}\n+12 to maximum Mana");
    assert_eq!(boots(&open).rule, "boots.open_prefix");
    assert_ne!(
        boots(&open.replace("25% to Fire", "24% to Fire")).rule,
        "boots.open_prefix"
    );
    assert_eq!(boots(&blocked).stats.open_prefixes, Some(0));
    assert_eq!(boots(&blocked).rule, "review.unmatched");
    assert_eq!(
        boots(&open.replace("Tier: 9", "Tier: ?"))
            .stats
            .open_prefixes,
        None
    );
}

#[test]
fn off_build_combinations() {
    for item in [
        include_str!("fixtures/valuable-caster.txt"),
        include_str!("fixtures/valuable-melee.txt"),
    ] {
        let result = one(item);
        assert_eq!(result.rule, "general.combination", "{result:?}");
        assert_eq!(result.action, Action::Review);
    }
}

#[test]
fn safety_checks_win() {
    let bow = REAL.split("\n\n").next().unwrap();
    for (from, to) in [
        ("Magic", "Unique"),
        ("Tier: 7", "Tier: 99"),
        ("Tier: 1", "Tier: 4"),
        ("1.30", "0.01"),
        ("33-68", "1-1"),
        ("1-41 (lightning)", "1-1 (lightning)"),
        ("Attack, Speed", "Attack, Speed, Fractured"),
        ("Item Level:", "Energy Shield: 1234\nItem Level:"),
        ("Item Level:", "Sockets: A\nItem Level:"),
        ("Greatbow", "Double Limb Bow"),
        ("Bows", "Waystones"),
        ("Item Level: 65", "Item Level: 57"),
        ("Crackling", "Unrecognised"),
        ("41(36-52)", "41(30-52)"),
        ("18(17-19)", "10"),
        ("Attack Speed", "Attack Power"),
        ("Attacks per Second: 1.30 (augmented)", ""),
        ("Physical Damage: 33-68", ""),
        ("Lightning Damage: 1-41 (lightning)", ""),
        ("33-68", "130-176"),
        ("Item Level: 65", "Item Level: 65\n--------\nCorrupted"),
        ("Prefix Modifier", "Fractured Prefix Modifier"),
        (
            "increased Attack Speed",
            "increased Attack Speed\n+2 to Level of all Projectile Skills",
        ),
    ] {
        let result = one(&bow.replace(from, to));
        assert_eq!(result.action, Action::Review, "{from} -> {to}: {result:?}");
    }
    let mut changed = Catalogue::bundled().clone();
    changed
        .modifiers
        .get_mut("LocalAddedLightningDamage4")
        .unwrap()
        .required_level += 1;
    assert_eq!(classify_with(bow, &changed)[0].rule, "protected.changed");
}

#[test]
fn inconsistent_local_rolls_cannot_lower_displayed_dps_into_disposal() {
    let bow = REAL.split("\n\n").next().unwrap();
    let elemental = bow
        .replace("1-41", "2-52")
        .replace("1(1-2) to 41", "2(1-2) to 52");
    assert_eq!(one(&elemental).stats.dps, Some(100.75));
    assert_eq!(
        one(&elemental.replace("1.30", "1.20")).rule,
        "protected.damage"
    );
    let physical = bow
        .replace("Crackling", "Annealed")
        .replace("Tier: 7", "Tier: 4")
        .replace("Lightning Damage: 1-41 (lightning)\n", "")
        .replace(
            "1(1-2) to 41(36-52) Lightning",
            "20(13-20) to 35(23-35) Physical",
        )
        .replace("33-68", "53-103");
    assert_eq!(one(&physical).action, Action::Review);
    let truncated = one(&physical.replace("53-103", "53-100"));
    assert_eq!(truncated.stats.dps, Some(99.45));
    assert_eq!(truncated.rule, "protected.damage");
}

#[test]
fn all_resistances_count_three_times_and_chaos_is_separate() {
    let text = RING
        .replace(
            "of the Whelpling\" (Tier: 8",
            "of the Kaleidoscope\" (Tier: 3",
        )
        .replace(
            "+8(6-10)% to Fire Resistance",
            "+10(9-11)% to all Elemental Resistances",
        )
        .replace("of the Storm", "of the Lost")
        .replace(
            "+17(16-20)% to Lightning Resistance",
            "+6(4-7)% to Chaos Resistance",
        );
    for (threshold, expected) in [(30, "profile.match"), (31, "value.low")] {
        let p = Profile::parse(&format!("[[review]]\nslot='ring'\nminimum={{elemental_resistance={threshold},chaos_resistance=6}}")).unwrap();
        let result = classify_using(&text, Catalogue::bundled(), &Rules::default(), &p);
        assert_eq!(result[0].rule, expected, "{result:?}");
    }
}

#[test]
fn craft_and_profile_signals_are_independent() {
    let text = "{ Prefix Modifier \"Virile\" (Tier: 2) }\n+120 to maximum Life\n{ Suffix Modifier \"of the Whelpling\" (Tier: 8) }\n+8% to Fire Resistance\n{ Suffix Modifier \"of the Seal\" (Tier: 8) }\n+7% to Cold Resistance";
    assert_eq!(boots(text).rule, "general.craft");
    let p = Profile::parse("[[review]]\nslot='caster'\nminimum={more_spell_damage=49}").unwrap();
    let items = classify_using(
        include_str!("fixtures/valuable-caster.txt"),
        Catalogue::bundled(),
        &Rules::default(),
        &p,
    );
    assert_eq!(items[0].reasons.len(), 2);
}

#[test]
fn profile_evasion_uses_displayed_rating() {
    let profile = Profile::parse("[[review]]\nslot='gloves'\nminimum={evasion=130}").unwrap();
    for (input, rule) in [
        (GLOVES.to_owned(), "profile.match"),
        (GLOVES.replace("136", "0"), "protected.properties"),
        (GLOVES.replace("136", "12"), "protected.properties"),
        (GLOVES.replace("136", "124"), "protected.properties"),
        (GLOVES.replace("136", "163"), "protected.properties"),
        (
            GLOVES.replace("Evasion Rating: 136 (augmented)", ""),
            "protected.properties",
        ),
    ] {
        let result = classify_using(&input, Catalogue::bundled(), &Rules::default(), &profile);
        assert_eq!(result[0].rule, rule);
    }
    let profile = Profile::parse("[[review]]\nslot='gloves'\nminimum={evasion=137}").unwrap();
    assert_eq!(
        classify_using(GLOVES, Catalogue::bundled(), &Rules::default(), &profile)[0].action,
        Action::Disenchant
    );
    assert_eq!(
        one(&GLOVES.replace("136", "163")).rule,
        "protected.properties"
    );
}

#[test]
fn contradictory_properties_and_trailing_special_states_prevent_disposal() {
    let bow = REAL.split("\n\n").next().unwrap();
    for property in [
        "Attacks per Second: 2.50",
        "Energy Shield: 99",
        "Desecrated",
        "Mirrored",
        "Corrupted",
        "Unidentified",
        "Block Chance: 50%",
        "Unknown Field: yes",
    ] {
        assert_eq!(
            one(&format!("{bow}\n\n{property}")).action,
            Action::Review,
            "{property}"
        );
    }
    assert_eq!(
        one(&bow.replace("Attack, Speed", "Attack, Speed, Mirrored")).rule,
        "protected.special"
    );
    for property in [
        "Block Chance: 50%",
        "Critical Hit Chance: 5%",
        "Requires: Mirrored",
    ] {
        let input = RING.replace("Item Level:", &format!("{property}\nItem Level:"));
        assert_eq!(one(&input).action, Action::Review, "{property}");
    }
}

#[test]
fn exceptional_critical_chance_and_invalid_requirements_are_protected() {
    let bow = REAL.split("\n\n").next().unwrap();
    for high in ["10.01%", "18.45%", "100%"] {
        let result = one(&bow.replace("6.50%", high));
        assert_eq!(result.action, Action::Review);
        assert_eq!(result.rule, "protected.properties");
    }
    for (field, invalid) in [
        ("6.50%", "100.01%"),
        ("6.50%", "0%"),
        ("6.50%", "NaN%"),
        ("Level 58", "Level 9999"),
        ("Level 58", "Level 0"),
        ("66 Str", "9999 Str"),
        ("66 Str", "66 Dex"),
        ("66 Str", "66 (unmet) Dex"),
        ("66 Str", "66 (unmet) (unmet) Str"),
        ("Level 58", "Level 9999 (unmet)"),
        ("66 Dex", "Level 67"),
    ] {
        let result = one(&bow.replace(field, invalid));
        assert_eq!(result.action, Action::Review, "{invalid}");
        assert_eq!(result.rule, "protected.incomplete");
    }
}

#[test]
fn copied_properties_preserve_disposal_checks() {
    let bow = REAL.split("\n\n").next().unwrap();
    let combined = bow
        .replace("Lightning Damage:", "Elemental Damage:")
        .replace("Level 58, 66 Str", "Level 58 (unmet), 66 (unmet) Str");
    let result = one(&combined);
    assert_eq!(result.action, Action::Vendor);
    assert_eq!(result.stats.dps, Some(92.95));
    for line in [
        "Elemental Damage: 1-41 (lightning), 1-2 (lightning)",
        "Elemental Damage: 1-41 (lightning), 2-1 (fire)",
        "Elemental Damage: 1-41 (lightning), 2-3",
        "Elemental Damage: 1-41 (lightning), 2-3 (poison)",
        "Elemental Damage: 1-41 (lightning)\nLightning Damage: 1-41",
        "Lightning Damage: 1-41\nElemental Damage: 1-41 (lightning)",
        "Grants Skill: Level 14",
    ] {
        let result = one(&combined.replace("Elemental Damage: 1-41 (lightning)", line));
        assert_eq!(result.action, Action::Review, "{line}");
        assert_eq!(result.rule, "protected.incomplete", "{line}");
    }
    let granted = combined.replace("Item Level:", "Grants Skill: Spear Throw\nItem Level:");
    assert_eq!(one(&granted).rule, "protected.skills");
}
