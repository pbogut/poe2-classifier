use poe2_classifier::{Action, Catalogue, Profile, Rules, classify, classify_using, classify_with};

const COPIED: &str = include_str!("fixtures/copied.txt");
const DEFAULTS: &str = include_str!("../config/rules.toml");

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
