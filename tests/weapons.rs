use poe2_classifier::{Action, Catalogue, Profile, Rules, classify, classify_using, classify_with};

const COPIED: &str = include_str!("fixtures/copied.txt");
const DEFAULTS: &str = include_str!("../config/rules.toml");

#[test]
fn leech_alone_is_not_an_offensive_modifier_in_review_statistics() {
    let bow = r#"Item Class: Bows
Rarity: Magic
Greatbow of the Arid
--------
Physical Damage: 33-68
Critical Hit Chance: 6.50%
Attacks per Second: 1.10
Item Level: 65
--------
{ Implicit Modifier }
+20% to Maximum Quality
50% reduced Projectile Range
--------
{ Suffix Modifier "of the Arid" (Tier: 3) }
Leeches 6.71(6-6.9)% of Physical Damage as Mana"#;
    let rules = Rules::parse(
        &DEFAULTS.replace("allow_utility_rolls = true", "allow_utility_rolls = false"),
    )
    .unwrap();
    let items = classify_using(bow, Catalogue::bundled(), &rules, &Profile::default());
    assert_eq!(items[0].rule, "review.unmatched");
    assert_eq!(items[0].review_category, None);
}

#[test]
fn high_innate_critical_chance_is_distinct_from_a_local_bonus() {
    let staff = r#"Item Class: Quarterstaves
Rarity: Rare
Carrion Spell
Sinister Quarterstaff
--------
Physical Damage: 79-123 (augmented)
Critical Hit Chance: 13.00%
Attacks per Second: 1.30
Item Level: 67
--------
{ Prefix Modifier "Annealed" (Tier: 4) }
Adds 25(17-27) to 33(30-45) Physical Damage
{ Prefix Modifier "Hunter's" (Tier: 3) }
+339(237-346) to Accuracy Rating
{ Suffix Modifier "of the Proficient" (Tier: 1) }
35% reduced Attribute Requirements
{ Suffix Modifier "of Victory" (Tier: 7) }
Gain 9(7-9) Life per enemy killed
{ Suffix Modifier "of the Arid" (Tier: 3) }
Leeches 6.71(6-6.9)% of Physical Damage as Mana"#;
    assert_eq!(classify(staff)[0].action, Action::Disenchant);
    for changed in [
        staff.replace("13.00%", "13.01%"),
        staff.replace("13.00%", "10%"),
        staff.replace("79-123", "78-123"),
        staff.replace("6.71(", "6.713("),
    ] {
        assert_eq!(classify(&changed)[0].action, Action::Review);
    }
    for flag in [
        "allow_base_critical",
        "allow_moderate_secondary",
        "allow_utility_rolls",
    ] {
        let strict = Rules::parse(&DEFAULTS.replace(&format!("{flag} = true"), "")).unwrap();
        let result = classify_using(staff, Catalogue::bundled(), &strict, &Profile::default());
        assert_eq!(result[0].action, Action::Review, "{flag}");
    }
}

#[test]
fn low_dps_weapons_need_the_exact_base_implicit() {
    let bow = r#"Item Class: Bows
Rarity: Magic
Double Limb Bow of the Talented
--------
Physical Damage: 37-55
Critical Hit Chance: 5.00%
Attacks per Second: 1.15
Item Level: 66
--------
{ Implicit Modifier }
Repeatable Attacks have 22(20-25)% chance to Repeat an additional time
{ Suffix Modifier "of the Talented" (Tier: 3) }
25% reduced Attribute Requirements"#;
    assert_eq!(classify(bow)[0].action, Action::Vendor);
    let staff = bow
        .replace("Bows", "Quarterstaves")
        .replace("Double Limb Bow", "Aeonic Quarterstaff")
        .replace("37-55", "49-82")
        .replace("5.00%", "10.00%")
        .replace("1.15", "1.30\nSockets: S S")
        .replace(
            "Repeatable Attacks have 22(20-25)% chance to Repeat an additional time",
            "You can apply an additional Curse",
        );
    assert_eq!(classify(&staff)[0].action, Action::Salvage);
    for changed in [
        bow.replace("22(", "26("),
        bow.replace("time", "target"),
        bow.replace("Item Level:", "Reload Time: 0.95\nItem Level:"),
        staff.replace("Curse", "Mark"),
    ] {
        assert_eq!(classify(&changed)[0].action, Action::Review);
    }
}

#[test]
fn reload_time_must_match_the_crossbow_and_speed() {
    let crossbow = r#"Item Class: Crossbows
Rarity: Rare
Chimeric Core
Esoteric Crossbow
--------
Physical Damage: 56-117 (augmented)
Critical Hit Chance: 5.00%
Attacks per Second: 1.62 (augmented)
Reload Time: 0.85 (augmented)
Item Level: 65
--------
{ Implicit Modifier }
18(15-20)% chance to double Projectiles of Merging Skills
{ Prefix Modifier "Annealed" (Tier: 4) }
Adds 27(17-27) to 30(30-45) Physical Damage
{ Suffix Modifier "of Regrowth" (Tier: 2) }
Grants 4 Life per Enemy Hit
{ Suffix Modifier "of the Remora" (Tier: 3) }
Leeches 7.2(7-7.9)% of Physical Damage as Life
{ Suffix Modifier "of Mastery" (Tier: 3) }
12(11-13)% increased Attack Speed"#;
    assert_eq!(classify(crossbow)[0].action, Action::Disenchant);
    let plain = crossbow
        .replace("1.62 (augmented)", "1.45")
        .replace("0.85 (augmented)", "0.95")
        .replace("of Mastery\" (Tier: 3)", "of Anger\" (Tier: 5)")
        .replace(
            "12(11-13)% increased Attack Speed",
            "+12(12-13)% to Critical Damage Bonus",
        );
    assert_eq!(classify(&plain)[0].action, Action::Disenchant);
    for changed in [
        crossbow.replace("0.85", "0.95"),
        crossbow.replace("0.85", "0.850"),
        crossbow.replace("Reload Time: 0.85 (augmented)\n", ""),
        crossbow.replace("Item Level:", "Reload Time: 0.85\nItem Level:"),
        crossbow.replace("Merging", "Projectile"),
        crossbow.replace("1.62", "1.61"),
    ] {
        assert_eq!(classify(&changed)[0].action, Action::Review);
    }
}

#[test]
fn copied_staff_and_bow_are_reviewed_for_their_rolls() {
    let items = classify(include_str!("fixtures/levels.txt"));
    let bow = items.iter().find(|r| r.name == "Dragon Barrage").unwrap();
    assert_eq!(bow.action, Action::Review);
    assert_eq!(bow.stats.open_prefixes, Some(1));
    assert_eq!(bow.stats.dps, Some(146.625));
    assert!(bow.reasons[0].contains("T1 Leeches 9.04% of Physical Damage as Life"));
    assert!(bow.reasons[0].contains("T1 Leeches 8.45% of Physical Damage as Mana"));
    let staff = items.iter().find(|r| r.name == "Apocalypse Pile").unwrap();
    assert_eq!(staff.action, Action::Review);
    assert_eq!(staff.stats.open_prefixes, Some(1));
    assert!(staff.reasons[0].contains("275 mana") && staff.reasons[0].contains("39"));
}

#[test]
fn weak_heavy_bow_and_roaring_staff_need_matching_base_effects() {
    let bow = "Item Class: Bows
Rarity: Magic
Heavy Bow of Conquest
--------
Physical Damage: 45-75
Critical Hit Chance: 5.00%
Attacks per Second: 1.15
Item Level: 61
--------
{ Implicit Modifier }
Mark Skills have +1 to Limit
--------
{ Suffix Modifier \"of Conquest\" (Tier: 5) }
Gain 21(19-28) Life per enemy killed";
    let staff = "Item Class: Staves
Rarity: Magic
Roaring Staff of Victory
--------
Item Level: 67
Grants Skill: Level 15 Unleash
--------
{ Suffix Modifier \"of Victory\" (Tier: 7) }
Gain 8(7-9) Life per enemy killed";
    let wand = staff
        .replace("Staves", "Wands")
        .replace("Roaring Staff", "Attuned Wand")
        .replace("Unleash", "Mana Drain");
    for text in [bow, staff, &wand] {
        assert_eq!(classify(text)[0].action, Action::Vendor);
    }
    for changed in [
        bow.replace("+1 to Limit", "+2 to Limit"),
        bow.replace("{ Implicit Modifier }\nMark Skills have +1 to Limit", ""),
        bow.replace("45-75", "45-76"),
        staff.replace("Level 15 Unleash", "Level 15 Firebolt"),
        staff.replace("Grants Skill: Level 15 Unleash", ""),
        wand.replace("Mana Drain", "Unleash"),
        staff
            .replace("Roaring Staff", "Icicle Staff")
            .replace("Unleash", "Firebolt"),
    ] {
        assert_eq!(classify(&changed)[0].action, Action::Review);
    }
}

#[test]
fn shared_implicits_do_not_bypass_crafting_base_protection() {
    for (class, name, properties, implicit) in [
        (
            "Bows",
            "Warbow",
            "Physical Damage: 46-77\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.10",
            "+20% to Maximum Quality\n50% reduced Projectile Range",
        ),
        (
            "Daggers",
            "Storm Dagger",
            "Physical Damage: 10-60\nLightning Damage: 4-25 (lightning)\nCritical Hit Chance: 15.00%\nAttacks per Second: 1.70",
            "Impales inflicted with this Weapon are Electrified",
        ),
    ] {
        let text = format!(
            "Item Class: {class}\nRarity: Magic\n{name} of Victory\n--------\n{properties}\nItem Level: 83\n--------\n{{ Implicit Modifier }}\n{implicit}\n--------\n{{ Suffix Modifier \"of Victory\" (Tier: 7) }}\nGain 8(7-9) Life per enemy killed"
        );
        assert_eq!(classify(&text)[0].rule, "general.crafting_base");
    }
}

#[test]
fn copied_attacks_require_every_displayed_component() {
    let dagger = COPIED.split("\n\n").next().unwrap();
    let spear = COPIED.split("\n\n").nth(2).unwrap();
    for (text, slot, dps, cap, below) in [
        (dagger, "dagger", 95.2, 110, 95),
        (spear, "spear", 157.6, 170, 157),
    ] {
        let results = classify(text);
        assert_eq!(results[0].action, Action::Disenchant);
        assert_eq!(results[0].stats.dps, Some(dps));
        let profile =
            Profile::parse(&format!("[[review]]\nslot='{slot}'\nminimum={{dps={dps}}}")).unwrap();
        let data = Catalogue::bundled();
        assert_eq!(
            classify_using(text, data, &Rules::default(), &profile)[0].rule,
            "profile.match"
        );
        let strict = Rules::parse(&DEFAULTS.replace(
            &format!("max_{slot}_dps = {cap}"),
            &format!("max_{slot}_dps = {below}"),
        ))
        .unwrap();
        assert_eq!(
            classify_using(text, data, &strict, &Profile::default())[0].action,
            Action::Review
        );
        let socketed = text.replace("Item Level:", "Sockets: S\nItem Level:");
        assert_eq!(classify(&socketed)[0].action, Action::Salvage);
    }
    for (text, from, to) in [
        (dagger, "11-58", "11-57"),
        (dagger, "18.45%", "18.46%"),
        (dagger, "18.45%", "20.01%"),
        (dagger, "3-21", "3-20"),
        (dagger, ", 3-21 (lightning)", ""),
        (dagger, "Electrified", "Poisoned"),
        (dagger, "18(15-19)", "17(15-19)"),
        (spear, "Spear Throw", "Parry"),
        (spear, "Grants Skill: Spear Throw", ""),
        (spear, "Critical Hit Chance: 5.00%", ""),
        (spear, "5.00%", "5.10%"),
        (spear, "1.60", "1.61"),
        (spear, "2-49", "2-50"),
        (spear, "15-23", "14-23"),
        (spear, "Grants Skill:", "Corrupted\nGrants Skill:"),
    ] {
        assert_eq!(
            classify(&text.replace(from, to))[0].action,
            Action::Review,
            "{from} -> {to}"
        );
    }
    let mut changed = Catalogue::bundled().clone();
    changed
        .modifiers
        .get_mut("SpearImplicitDisplaySpearThrow1")
        .unwrap()
        .text = Some("Changed".into());
    changed
        .modifiers
        .get_mut("DaggerImplicitLightningDamageAndElectricImpales1")
        .unwrap()
        .lightning_conversion = Some(29);
    assert_eq!(classify_with(spear, &changed)[0].rule, "protected.changed");
    assert_eq!(classify_with(dagger, &changed)[0].action, Action::Review);
    let quick = format!(
        "{}\n{{ Suffix Modifier \"of Skill\" (Tier: 8) }}\n6(5-7)% increased Attack Speed",
        dagger.replace("1.70", "1.80")
    );
    let result = classify(&quick);
    assert_eq!(result[0].stats.dps, Some(100.8));
    assert_eq!(result[0].rule, "review.unmatched");
}

#[test]
fn displayed_and_local_critical_limits_are_independent() {
    let dagger = COPIED.split("\n\n").next().unwrap();
    let check = |field: &str, value: &str| {
        let rules = Rules::parse(&DEFAULTS.replace(field, value)).unwrap();
        classify_using(dagger, Catalogue::bundled(), &rules, &Profile::default())[0].rule
    };
    let displayed = "max_dagger_displayed_critical_percent = 20";
    let increased = "max_increased_critical_percent = 26";
    assert_eq!(
        check(displayed, "max_dagger_displayed_critical_percent = 18"),
        "protected.properties"
    );
    assert_eq!(
        check(increased, "max_increased_critical_percent = 22"),
        "review.unmatched"
    );
    assert_eq!(
        check(increased, "max_increased_critical_percent = 23"),
        "weapon.low_dps"
    );
    assert!(
        Rules::parse(&DEFAULTS.replace(displayed, "max_dagger_displayed_critical_percent = 101"))
            .is_err()
    );
}

#[test]
fn low_damage_attack_classes_can_have_one_weak_roll() {
    for (class, base, damage, aps, crit, skill) in [
        ("Bows", "Crude Bow", "6-9", "1.20", 5, ""),
        ("Crossbows", "Makeshift Crossbow", "6-11", "1.60", 5, ""),
        ("One Hand Maces", "Wooden Club", "6-10", "1.45", 5, ""),
        ("Two Hand Maces", "Felled Greatclub", "11-15", "1.20", 5, ""),
        ("Daggers", "Glass Shank", "4-7", "1.85", 15, ""),
        ("Spears", "Hardwood Spear", "5-9", "1.60", 5, "Spear Throw"),
        ("One Hand Swords", "Shortsword", "6-9", "1.55", 5, "Parry"),
        (
            "Two Hand Swords",
            "Corroded Longsword",
            "9-14",
            "1.30",
            5,
            "",
        ),
        ("One Hand Axes", "Dull Hatchet", "4-10", "1.50", 5, ""),
        ("Two Hand Axes", "Splitting Greataxe", "8-18", "1.20", 5, ""),
        ("Claws", "Crude Claw", "4-10", "1.65", 5, ""),
        ("Flails", "Splintered Flail", "6-9", "1.45", 10, ""),
        (
            "Quarterstaves",
            "Wrapped Quarterstaff",
            "7-12",
            "1.40",
            10,
            "",
        ),
        ("Talismans", "Changeling Talisman", "8-13", "1.25", 8, ""),
        ("Traps", "Basket Trap", "6-9", "1.80", 10, "Shrapnel Trap"),
    ] {
        let grant = if skill.is_empty() {
            String::new()
        } else {
            format!("Grants Skill: {skill}\n")
        };
        let text = format!(
            "Item Class: {class}\nRarity: Magic\n{base} of Success\n--------\nPhysical Damage: {damage}\nCritical Hit Chance: {crit}.00%\nAttacks per Second: {aps}\nItem Level: 67\n{grant}--------\n{{ Suffix Modifier \"of Success\" (Tier: 8) }}\nGain 4(4-6) Life per enemy killed"
        );
        let result = classify(&text);
        assert_eq!(result[0].action, Action::Vendor, "{base}: {result:?}");
        assert_eq!(
            classify(&text.replace("of Success\n", "of Victory\n"))[0].action,
            Action::Review
        );
    }
}

#[test]
fn exceptional_speed_needs_a_full_low_damage_greatbow() {
    let bow = include_str!("fixtures/real.txt")
        .split("\n\n")
        .next()
        .unwrap();
    let speed_only = bow.replace("Crackling Greatbow", "Greatbow")
        .replace("Lightning Damage: 1-41 (lightning)\n", "")
        .replace("{ Prefix Modifier \"Crackling\" (Tier: 7) — Damage, Elemental, Lightning, Attack }\nAdds 1(1-2) to 41(36-52) Lightning Damage\n", "");
    assert_eq!(classify(&speed_only)[0].rule, "review.unmatched");
    assert_eq!(
        classify(&bow.replace("18(17-19)", "18.1(17-19)"))[0].action,
        Action::Review
    );
}

#[test]
fn ordinary_casters_require_verified_skill_and_weak_rolls() {
    let wand = COPIED.split("\n\n").nth(3).unwrap();
    assert_eq!(classify(wand)[0].action, Action::Salvage);
    let plain = wand.replace("Quality: +10% (augmented)", "");
    assert_eq!(classify(&plain)[0].action, Action::Vendor);
    let staff = plain
        .replace("Wands", "Staves")
        .replace("Searing Wand", "Ashen Staff")
        .replace("Burning Effigy", "Firebolt");
    assert_eq!(classify(&staff)[0].action, Action::Vendor);
    for (from, to) in [
        ("Level 14", "Level 16"),
        ("Level 14 ", ""),
        ("Burning Effigy", "Firebolt"),
        ("Grants Skill: Level 14 Burning Effigy", ""),
        ("Searing Wand", "Runeforged Searing Wand"),
        ("Searing Wand", "Searing Wand of Victory"),
        ("8(7-9)", "8.5(7-9)"),
        ("Quality: +10%", "Quality: +21%"),
        ("Gain 8", "+2 to Level of all Spell Skills\nGain 8"),
    ] {
        assert_eq!(
            classify(&wand.replace(from, to))[0].action,
            Action::Review,
            "{to}"
        );
    }
    let mut changed = Catalogue::bundled().clone();
    changed.bases.get_mut("Searing Wand").unwrap()[0].skill = None;
    assert_eq!(classify_with(wand, &changed)[0].rule, "protected.changed");
    let strict =
        Rules::parse(&DEFAULTS.replace("max_skill_level = 15", "max_skill_level = 13")).unwrap();
    assert_eq!(
        classify_using(wand, Catalogue::bundled(), &strict, &Profile::default())[0].action,
        Action::Review
    );
}

#[test]
fn staves_have_their_own_weak_spell_and_cast_tiers() {
    let base = "Item Class: Staves\nRarity: Magic\nNAME\n--------\nItem Level: 67\nGrants Skill: Level 14 Firebolt\n--------";
    let prefix = "{ Prefix Modifier \"Apprentice's\" (Tier: 8) }\n37(32-37)% more Spell Damage";
    let suffix = "{ Suffix Modifier \"of Talent\" (Tier: 7) }\n18(14-18)% increased Cast Speed";
    for (name, stats) in [
        ("Apprentice's Ashen Staff", prefix),
        ("Ashen Staff of Talent", suffix),
    ] {
        let text = format!("{}\n{stats}", base.replace("NAME", name));
        assert_eq!(classify(&text)[0].action, Action::Vendor);
    }
    let pair = format!(
        "{}\n{prefix}\n{suffix}",
        base.replace("NAME", "Apprentice's Ashen Staff of Talent")
    );
    assert_eq!(classify(&pair)[0].rule, "review.unmatched");
}

#[test]
fn keep_spell_damage_and_cast_speed_together() {
    let wand = COPIED.split("\n\n").nth(3).unwrap()
        .replace("Searing Wand", "Apprentice's Searing Wand")
        .replace("{ Suffix", "{ Prefix Modifier \"Apprentice's\" (Tier: 8) }\n22(20-23)% more Spell Damage\n{ Suffix");
    assert_eq!(classify(&wand)[0].action, Action::Salvage);
    let pair = wand.replace("of Victory", "of Talent").replace(
        "Gain 8(7-9) Life per enemy killed",
        "10(9-12)% increased Cast Speed",
    );
    assert_eq!(classify(&pair)[0].rule, "review.unmatched");
    let profile =
        Profile::parse("[[review]]\nslot='caster'\nminimum={more_spell_damage=22}").unwrap();
    assert_eq!(
        classify_using(&wand, Catalogue::bundled(), &Rules::default(), &profile)[0].rule,
        "profile.match"
    );
}
