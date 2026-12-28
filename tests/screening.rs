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
        CAP.replace("65", "64"),
        CAP.replace("Plumed", "Unknown"),
        format!("{CAP}\n+75 to maximum Life (rune)"),
        format!("{CAP}\n{{ Suffix Modifier \"of the Fox\" (Tier: 6) }}\n+15 to Dexterity"),
        format!("{CAP}\nUnidentified"),
        focus.replace("70", "71"),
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
    for value in [0, 71] {
        assert!(
            Rules::parse(
                &DEFAULTS.replace("min_item_level = 65", &format!("min_item_level = {value}"))
            )
            .is_err()
        );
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
        ring.replace("67", "71"),
    ] {
        assert_eq!(classify(&text)[0].action, Action::Review);
    }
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
