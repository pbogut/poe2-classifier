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
