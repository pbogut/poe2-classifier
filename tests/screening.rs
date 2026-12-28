use poe2_classifier::{Action, Catalogue, Profile, Rules, classify, classify_using};

const DEFAULTS: &str = include_str!("../config/rules.toml");

fn action(input: &str, settings: &str) -> Action {
    let rules = Rules::parse(settings).unwrap();
    classify_using(input, Catalogue::bundled(), &rules, &Profile::default())[0].action
}

const CAP: &str = "Item Class: Helmets
Rarity: Normal
Plumed Cap
--------
Evasion Rating: 279
Sockets: S
Item Level: 65";

#[test]
fn normal_salvage_requires_verified_plain_gear_and_material() {
    let result = &classify(CAP)[0];
    assert_eq!(result.rule, "normal.salvage");
    assert_eq!(result.action, Action::Salvage);
    assert_eq!(result.stats.open_prefixes, None);
    let focus = "Item Class: Foci
Rarity: Normal
Superior Radiant Focus
--------
Quality: +14% (augmented)
Energy Shield: 58 (augmented)
Item Level: 70";
    let staff = "Item Class: Staves
Rarity: Normal
Superior Sanctified Staff
--------
Quality: +6% (augmented)
Item Level: 67
Grants Skill: Level 15 Consecrate";
    let bow = "Item Class: Bows
Rarity: Normal
Heartwood Shortbow
--------
Physical Damage: 41-76
Critical Hit Chance: 5.00%
Attacks per Second: 1.25
Sockets: S
Item Level: 68";
    for text in [focus, staff, bow] {
        assert_eq!(classify(text)[0].action, Action::Salvage, "{text}");
    }
    for bad in [
        CAP.replace("279", "280"),
        CAP.replace("Sockets: S", ""),
        CAP.replace("Sockets: S", "Sockets: S J"),
        CAP.replace("Sockets: S", "Sockets: S S S"),
        CAP.replace("Item Level: 65", "Item Level: 60"),
        CAP.replace("Plumed", "Unknown"),
        format!("{CAP}\n+75 to maximum Life (rune)"),
        format!("{CAP}\n{{ Suffix Modifier \"of the Fox\" (Tier: 6) }}\n+15 to Dexterity"),
        format!("{CAP}\nUnidentified"),
        focus.replace("14%", "21%"),
        staff.replace("Consecrate", "Firebolt"),
        bow.replace("41-76", "41-77"),
        bow.replace("Heartwood Shortbow", "Double Limb Bow"),
    ] {
        assert_eq!(classify(&bad)[0].action, Action::Review, "{bad}");
    }
}

#[test]
fn normal_salvage_respects_settings_and_profile() {
    for rules in [
        DEFAULTS.replace("prefer_salvage = true", "prefer_salvage = false"),
        DEFAULTS.replace("salvage_normal = true", "salvage_normal = false"),
        DEFAULTS.replace("[general]", "[general]\ncrafting_bases=['Plumed Cap']"),
        DEFAULTS
            .split("[disposal.screening]")
            .next()
            .unwrap()
            .into(),
    ] {
        assert_eq!(action(CAP, &rules), Action::Review);
    }
    let profile = Profile::parse("[[review]]\nslot='helmet'\nminimum={evasion=270}").unwrap();
    assert_eq!(
        classify_using(CAP, Catalogue::bundled(), &Rules::default(), &profile)[0].rule,
        "profile.match"
    );
    let rules_with_legacy_level_bounds = DEFAULTS.replace(
        "[disposal.screening]",
        "[disposal.screening]\nmin_item_level=65\nmax_item_level=70",
    );
    for level in [61, 64, 71, 85, 100] {
        let text = CAP.replace("Item Level: 65", &format!("Item Level: {level}"));
        assert_eq!(
            action(&text, &rules_with_legacy_level_bounds),
            Action::Salvage
        );
        assert_eq!(classify(&text)[0].action, Action::Salvage);
    }
}

#[test]
fn magic_quivers_distinguish_projectile_speed_from_attack_power() {
    let quiver = r#"Item Class: Quivers
Rarity: Magic
Quick Two-Point Quiver of the Fox
--------
Item Level: 66
{ Implicit Modifier }
23(20-30)% increased Accuracy Rating
{ Prefix Modifier "Quick" (Tier: 3) }
30(26-30)% increased Projectile Speed
{ Suffix Modifier "of the Fox" (Tier: 6) }
+15(13-16) to Dexterity
--------
Can only be equipped if you are wielding a Bow."#;
    assert_eq!(classify(quiver)[0].rule, "quiver.utility");
    let damage = quiver
        .replace("Quick", "Trenchant")
        .replace("Tier: 3", "Tier: 5")
        .replace(
            "30(26-30)% increased Projectile Speed",
            "24(21-25)% increased Damage with Bow Skills",
        );
    let speed = quiver
        .replace("of the Fox", "of Ease")
        .replace("Tier: 6", "Tier: 3")
        .replace(
            "+15(13-16) to Dexterity",
            "10(8-10)% increased Attack Speed",
        );
    for text in [damage, speed] {
        assert_eq!(classify(&text)[0].rule, "review.unmatched");
    }
    for text in [
        quiver.replace("23(", "31("),
        quiver.replace("Quick", "Unknown"),
        quiver.replace("30(", "29.5("),
        quiver.replace("Two-Point", "Primed").replace(
            "23(20-30)% increased Accuracy Rating",
            "8(7-10)% increased Attack Speed",
        ),
    ] {
        assert_eq!(classify(&text)[0].action, Action::Review);
    }
    assert_eq!(
        action(
            quiver,
            &DEFAULTS.replace("max_projectile_speed = 30", "max_projectile_speed = 29")
        ),
        Action::Review
    );
}

#[test]
fn isolated_support_rolls_require_a_verified_base_and_no_profile_match() {
    let ring = r#"Item Class: Rings
Rarity: Magic
Teal Amethyst Ring
--------
Item Level: 67
{ Implicit Modifier }
+10(7-13)% to Chaos Resistance
{ Prefix Modifier "Teal" (Tier: 9) }
+52(35-54) to maximum Mana"#;
    let boots = r#"Item Class: Boots
Rarity: Magic
Studded Sandals of the Savant
--------
Energy Shield: 58
Sockets: S
Item Level: 66
{ Suffix Modifier "of the Savant" (Tier: 2) }
+28(28-30) to Intelligence"#;
    assert_eq!(classify(ring)[0].rule, "jewellery.utility");
    assert_eq!(classify(boots)[0].action, Action::Salvage);
    let legacy = DEFAULTS.split("[disposal.screening.magic]").next().unwrap();
    assert_eq!(action(boots, legacy), Action::Review);
    let stacked = boots
        .replace("Boots", "Amulets")
        .replace("Studded Sandals", "Lapis Amulet")
        .replace(
            "Energy Shield: 58\nSockets: S\nItem Level: 66",
            "Item Level: 67\n{ Implicit Modifier }\n+15(10-15) to Intelligence",
        );
    assert_eq!(classify(&stacked)[0].rule, "review.unmatched");
    assert_eq!(
        action(
            &stacked,
            &DEFAULTS.replace("max_support_attribute = 30", "max_support_attribute = 43")
        ),
        Action::Vendor
    );
    for text in [
        boots.replace("58", "59"),
        boots.replace("Energy Shield: 58", ""),
    ] {
        assert_eq!(classify(&text)[0].action, Action::Review);
    }
    assert_eq!(
        classify(&ring.replace("Item Level: 67", "Item Level: 71"))[0].action,
        Action::Vendor
    );
    assert_eq!(
        action(
            ring,
            &DEFAULTS.replace("max_support_mana = 100", "max_support_mana = 51")
        ),
        Action::Review
    );
    let profile = Profile::parse("[[review]]\nslot='ring'\nminimum={chaos_resistance=10}").unwrap();
    assert_eq!(
        classify_using(ring, Catalogue::bundled(), &Rules::default(), &profile)[0].rule,
        "profile.match"
    );
}

#[test]
fn relative_dps_requires_both_limits_and_no_attack_speed() {
    let bow = r#"Item Class: Bows
Rarity: Magic
Glaciated Ironwood Shortbow
--------
Physical Damage: 41-76
Cold Damage: 36-54 (cold)
Critical Hit Chance: 5.00%
Attacks per Second: 1.25
Item Level: 68
{ Prefix Modifier "Glaciated" (Tier: 4) }
Adds 36(31-38) to 54(47-59) Cold Damage"#;
    let result = &classify(bow)[0];
    assert_eq!(result.stats.dps, Some(129.375));
    assert_eq!(result.rule, "weapon.relative_dps");
    assert_eq!(result.action, Action::Vendor);
    for (setting, old, below, above) in [
        ("max_base_dps_percent", 200, 176, 177),
        ("max_class_limit_percent", 150, 129, 130),
    ] {
        let changed = |value| {
            DEFAULTS.replace(
                &format!("{setting} = {old}"),
                &format!("{setting} = {value}"),
            )
        };
        assert_eq!(action(bow, &changed(below)), Action::Review);
        assert_eq!(action(bow, &changed(above)), Action::Vendor);
    }
    let quick = format!(
        "{}\n{{ Suffix Modifier \"of Skill\" (Tier: 5) }}\n6(5-7)% increased Attack Speed",
        bow.replace("Shortbow", "Shortbow of Skill")
            .replace("1.25", "1.33")
    );
    assert_eq!(classify(&quick)[0].rule, "review.unmatched");
    for text in [
        bow.replace("36-54", "36-55"),
        bow.replace("36(", "36.5("),
        bow.replace("Item Level: 68", "Item Level: 66"),
    ] {
        assert_eq!(classify(&text)[0].action, Action::Review);
    }
    assert_eq!(
        classify(&bow.replace("Item Level: 68", "Item Level: 85"))[0].action,
        Action::Vendor
    );
    let profile = Profile::parse("[[review]]\nslot='bow'\nminimum={dps=120}").unwrap();
    assert_eq!(
        classify_using(bow, Catalogue::bundled(), &Rules::default(), &profile)[0].rule,
        "profile.match"
    );
}

#[test]
fn small_local_critical_bonuses_need_a_verified_base_and_a_full_affix_side() {
    let weapon = r#"Item Class: Talismans
Rarity: Rare
Test Emblem
Condemned Talisman
--------
Physical Damage: 79-133
Critical Hit Chance: 10.08%
Attacks per Second: 1.15
Item Level: 66
{ Implicit Modifier }
16(10-20)% increased Effect of your Mark Skills
{ Prefix Modifier "Reaver's" (Tier: 6) }
25(25-34)% increased Physical Damage
+56(47-72) to Accuracy Rating
{ Suffix Modifier "of the Arid" (Tier: 3) }
Leeches 6.21(6-6.9)% of Physical Damage as Mana
{ Suffix Modifier "of Menace" (Tier: 6) }
12(10-16)% increased Critical Hit Chance
{ Suffix Modifier "of Nourishment" (Tier: 1) }
Grants 5 Life per Enemy Hit"#;
    assert_eq!(classify(weapon)[0].rule, "weapon.relative_dps");
    let boundary = weapon
        .replace("12(10-16)", "13(10-16)")
        .replace("10.08%", "10.17%");
    assert_eq!(
        action(
            &boundary,
            &DEFAULTS.replace(
                "max_critical_over_base_percent = 15",
                "max_critical_over_base_percent = 13"
            )
        ),
        Action::Disenchant
    );
    let open = weapon
        .replace(
            "Suffix Modifier \"of Nourishment\" (Tier: 1)",
            "Prefix Modifier \"Steady\" (Tier: 4)",
        )
        .replace(
            "Grants 5 Life per Enemy Hit",
            "+180(168-236) to Accuracy Rating",
        );
    assert_eq!(classify(&open)[0].rule, "review.unmatched");
    for rules in [
        DEFAULTS.replace(
            "max_local_critical_percent = 35",
            "max_local_critical_percent = 11",
        ),
        DEFAULTS.replace(
            "max_critical_over_base_percent = 15",
            "max_critical_over_base_percent = 11",
        ),
        DEFAULTS.replace("allow_base_critical = true", "allow_base_critical = false"),
        DEFAULTS.replace("allow_utility_rolls = true", "allow_utility_rolls = false"),
        DEFAULTS
            .split("[disposal.screening.attack]")
            .next()
            .unwrap()
            .into(),
    ] {
        assert_eq!(action(weapon, &rules), Action::Review);
    }
    for text in [
        weapon.replace("10.08%", "10.09%"),
        weapon.replace("Mark Skills", "Curse Skills"),
        weapon.replace("79-133", "79-134"),
        weapon
            .replace("12(10-16)", "16(10-16)")
            .replace("10.08%", "10.44%"),
    ] {
        assert_eq!(classify(&text)[0].action, Action::Review);
    }
}

#[test]
fn converted_base_damage_is_truncated_before_the_dps_comparison() {
    let dagger = r#"Item Class: Daggers
Rarity: Magic
Arcing Charged Dirk
--------
Physical Damage: 9-49
Lightning Damage: 6-103 (lightning)
Critical Hit Chance: 15.00%
Attacks per Second: 1.70
Item Level: 69
{ Implicit Modifier }
Impales inflicted with this Weapon are Electrified
{ Prefix Modifier "Arcing" (Tier: 5) }
Adds 3(1-4) to 82(63-82) Lightning Damage"#;
    assert_eq!(classify(dagger)[0].stats.dps, Some(141.95));
    assert_eq!(classify(dagger)[0].rule, "review.unmatched");
    let lower = dagger.replace("6-103", "6-99").replace("82(", "78(");
    assert_eq!(classify(&lower)[0].rule, "weapon.relative_dps");
}

#[test]
fn relative_dps_keeps_high_accuracy_and_multiple_moderate_affixes() {
    let spear = r#"Item Class: Spears
Rarity: Magic
Ranger's Orichalcum Spear
--------
Physical Damage: 46-62
Critical Hit Chance: 5.00%
Attacks per Second: 1.60
Item Level: 68
Grants Skill: Spear Throw
{ Prefix Modifier "Ranger's" (Tier: 2) }
+350(347-450) to Accuracy Rating"#;
    let weapon = r#"Item Class: Talismans
Rarity: Rare
Test Hope
Wingbeat Talisman
--------
Physical Damage: 76-136
Critical Hit Chance: 7.00%
Attacks per Second: 1.25
Item Level: 67
{ Prefix Modifier "Razor-sharp" (Tier: 3) }
Adds 26(21-32) to 43(36-54) Physical Damage
{ Suffix Modifier "of Infusion" (Tier: 6) }
Gain 6(6-9) Mana per enemy killed
{ Suffix Modifier "of the Goliath" (Tier: 3) }
+25(25-27) to Strength
{ Suffix Modifier "of the Philosopher" (Tier: 4) }
+22(21-24) to Intelligence"#;
    for text in [spear, weapon] {
        assert_eq!(classify(text)[0].rule, "review.unmatched");
    }
}

#[test]
fn rare_armour_checks_final_defences_and_support() {
    let robe = r#"Item Class: Body Armours
Rarity: Rare
Test Veil
Vile Robe
--------
Energy Shield: 247
Sockets: S
Item Level: 67
{ Prefix Modifier "High Priest's" (Tier: 3) }
+19(17-20) to maximum Energy Shield
30(27-32)% increased Energy Shield
{ Suffix Modifier "of the Whelpling" (Tier: 8) }
+8(6-10)% to Fire Resistance
{ Suffix Modifier "of Buffering" (Tier: 3) }
17(16-19)% increased Energy Shield Recharge Rate
{ Suffix Modifier "of Damping" (Tier: 5) }
39(36-40)% reduced Ignite Duration on you"#;
    assert_eq!(classify(robe)[0].rule, "armour.relative_defence");
    assert_eq!(classify(robe)[0].action, Action::Salvage);
    let quality = robe.replace("Energy Shield: 247", "Quality: +20%\nEnergy Shield: 296");
    let chaos = robe
        .replace("of the Whelpling\" (Tier: 8)", "of the Lost\" (Tier: 6)")
        .replace(
            "+8(6-10)% to Fire Resistance",
            "+5(4-7)% to Chaos Resistance",
        );
    for text in [&quality, &chaos] {
        assert_eq!(classify(text)[0].rule, "review.unmatched");
    }
    let defence_limit = |value| {
        DEFAULTS.replace(
            "max_base_defence_percent = 170",
            &format!("max_base_defence_percent = {value}"),
        )
    };
    assert_eq!(action(&quality, &defence_limit(174)), Action::Salvage);
    assert_eq!(action(robe, &defence_limit(144)), Action::Review);
    assert_eq!(action(robe, &defence_limit(145)), Action::Salvage);
    for text in [
        robe.replace("247", "246"),
        robe.replace("19(", "19.5("),
        robe.replace("Energy Shield: 247", ""),
        robe.split("{ Suffix Modifier \"of Damping")
            .next()
            .unwrap()
            .into(),
    ] {
        assert_eq!(classify(&text)[0].action, Action::Review);
    }
}

#[test]
fn hybrid_defences_require_both_ratings_and_little_life() {
    let helmet = r#"Item Class: Helmets
Rarity: Rare
Test Crown
Lavish Crown
--------
Armour: 246
Energy Shield: 70
Item Level: 68
{ Prefix Modifier "Dolphin's" (Tier: 3) }
30(27-32)% increased Armour and Energy Shield
+24(21-26) to maximum Mana
{ Prefix Modifier "Hunter's" (Tier: 3) }
+242(237-346) to Accuracy Rating
{ Prefix Modifier "Visionary's" (Tier: 2) }
33(33-38)% increased Armour and Energy Shield
+39(33-41) to maximum Life
{ Suffix Modifier "of the Cloud" (Tier: 8) }
+7(6-10)% to Lightning Resistance"#;
    assert_eq!(classify(helmet)[0].rule, "armour.relative_defence");
    for text in [
        helmet.replace("246", "245"),
        helmet.replace("70", "71"),
        helmet.replace("+39", "+40"),
        helmet.replace("Armour: 246", ""),
    ] {
        assert_eq!(classify(&text)[0].action, Action::Review);
    }
    let profile = Profile::parse("[[review]]\nslot='helmet'\nminimum={life=39}").unwrap();
    assert_eq!(
        classify_using(helmet, Catalogue::bundled(), &Rules::default(), &profile)[0].rule,
        "profile.match"
    );
}

#[test]
fn rare_casters_require_verified_skills_and_limited_total_mana() {
    let staff = r#"Item Class: Staves
Rarity: Rare
Test Post
Reaping Staff
--------
Item Level: 68
Grants Skill: Level 14 Reap
{ Prefix Modifier "Beryl" (Tier: 11) }
+27(20-28) to maximum Mana
{ Prefix Modifier "Wizard's" (Tier: 5) }
20(19-21)% more Spell Damage
+53(49-56) to maximum Mana
{ Suffix Modifier "of Bliss" (Tier: 3) }
70(60-74)% increased Mana Regeneration Rate
{ Suffix Modifier "of the Pupil" (Tier: 8) }
+7(5-8) to Intelligence"#;
    assert_eq!(classify(staff)[0].rule, "caster.utility");
    let moderate = staff
        .replace("of the Pupil\" (Tier: 8)", "of the Sage\" (Tier: 3)")
        .replace("+7(5-8) to Intelligence", "+25(25-27) to Intelligence")
        .replace("of Bliss\" (Tier: 3)", "of Elation\" (Tier: 4)")
        .replace("70(60-74)", "45(45-59)");
    let settings = DEFAULTS.replace("max_attribute = 16", "max_attribute = 25");
    assert_eq!(action(&moderate, &settings), Action::Review);
    let one = moderate
        .replace("of Elation\" (Tier: 4)", "of Joy\" (Tier: 5)")
        .replace("45(45-59)", "30(30-44)");
    assert_eq!(action(&one, &settings), Action::Disenchant);
    for text in [
        staff.replace("14 Reap", "16 Reap"),
        staff.replace("14 Reap", "14 Firebolt"),
        staff.replace("+27(", "+28("),
        staff.replace("20(19", "21(19"),
        staff.replace("70(60", "71(60"),
        staff.replace("70(60", "69.5(60"),
        format!(
            "{staff}\n{{ Suffix Modifier \"of Talent\" (Tier: 7) }}\n15(14-18)% increased Cast Speed"
        ),
    ] {
        assert_eq!(classify(&text)[0].action, Action::Review, "{text}");
    }
    for rules in [
        DEFAULTS.replace("max_skill_level = 15", "max_skill_level = 13"),
        DEFAULTS.replace(
            "max_staff_more_spell_percent = 37",
            "max_staff_more_spell_percent = 19",
        ),
        DEFAULTS.replace(
            "allow_moderate_secondary = true",
            "allow_moderate_secondary = false",
        ),
        DEFAULTS
            .split("[disposal.screening.rare]")
            .next()
            .unwrap()
            .into(),
    ] {
        assert_eq!(action(staff, &rules), Action::Review);
    }
}

#[test]
fn exposure_needs_to_be_low_and_unpaired() {
    let staff = r#"Item Class: Staves
Rarity: Rare
Test Pillar
Pyrophyte Staff
--------
Item Level: 67
Grants Skill: Level 14 Solar Orb
{ Prefix Modifier "Beryl" (Tier: 11) }
+21(20-28) to maximum Mana
{ Suffix Modifier "of the Student" (Tier: 7) }
+10(9-12) to Intelligence
{ Suffix Modifier "of Decline" (Tier: 2) }
30(25-40)% increased Exposure Effect
{ Suffix Modifier "of the Apt" (Tier: 4) }
20% reduced Attribute Requirements"#;
    assert_eq!(classify(staff)[0].rule, "caster.utility");
    let paired = format!(
        "{staff}\n{{ Prefix Modifier \"Wizard's\" (Tier: 5) }}\n19(19-21)% more Spell Damage\n+50(49-56) to maximum Mana"
    );
    for text in [paired, staff.replace("30(", "31(")] {
        assert_eq!(classify(&text)[0].rule, "review.unmatched");
    }
}
