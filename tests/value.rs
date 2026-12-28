use poe2_classifier::{Action, Catalogue, Profile, Rules, classify, classify_using};

const ARMOUR: &str = include_str!("fixtures/armour.txt");
const RING: &str = include_str!("fixtures/weak-ring.txt");
const GLOVES: &str = r#"Item Class: Gloves
Rarity: Rare
Test Grip
Bound Cuffs
--------
Armour: 145 (augmented)
Energy Shield: 41 (augmented)
Item Level: 67
{ Prefix Modifier "Infused" (Tier: 4) }
63(56-67)% increased Armour and Energy Shield
{ Prefix Modifier "Scorching" (Tier: 4) }
Adds 12(11-16) to 26(21-26) Fire damage to Attacks
{ Prefix Modifier "Opalescent" (Tier: 3) }
+89(80-89) to maximum Mana
{ Suffix Modifier "of Renown" (Tier: 1) }
16(14-16)% increased Attack Speed
{ Suffix Modifier "of the Desperate" (Tier: 1) }
Leech 8.08(8-8.9)% of Physical Attack Damage as Mana"#;

#[test]
fn complementary_attack_rolls_use_actual_damage() {
    let result = &classify(GLOVES)[0];
    assert_eq!(result.rule, "attack.combination");
    assert!(result.reasons[0].contains("16% attack speed"));
    let incomplete = GLOVES.replace("Energy Shield: 41 (augmented)\n", "");
    assert_eq!(classify(&incomplete)[0].action, Action::Invalid);
    let without_speed = GLOVES.replace(
        "{ Suffix Modifier \"of Renown\" (Tier: 1) }\n16(14-16)% increased Attack Speed\n",
        "",
    );
    assert_eq!(classify(&without_speed)[0].action, Action::Disenchant);
}

#[test]
fn special_implicit_and_explicit_charm_protection() {
    let ring = "Item Class: Rings\nRarity: Normal\nUnset Ring\n--------\nItem Level: 70\n{ Implicit Modifier }\nGrants 1 additional Skill Slot";
    assert_eq!(classify(ring)[0].rule, "general.skill_slot");
    let rules = Rules::parse(
        &include_str!("../config/rules.toml").replace("max_charm_duration_percent = 35", ""),
    )
    .unwrap();
    let charm = include_str!("fixtures/queued.txt")
        .split("\n\n")
        .next()
        .unwrap();
    assert_eq!(
        classify_using(charm, Catalogue::bundled(), &rules, &Profile::default())[0].rule,
        "protected.charm"
    );
}

#[test]
fn three_to_six_affixes_do_not_earn_review() {
    let three = RING.rsplit_once("{ Suffix").unwrap().0;
    for text in [
        three,
        RING,
        ARMOUR.split("\n\n").next().unwrap(),
        ARMOUR.split("\n\n").nth(2).unwrap(),
    ] {
        let row = &classify(text)[0];
        assert_eq!(row.action, Action::Disenchant, "{row:?}");
        assert_eq!(row.rule, "value.low");
    }
    let six = ARMOUR.split("\n\n").nth(2).unwrap();
    let profile = Profile::parse("[[review]]\nslot='gloves'\nminimum={life=105}").unwrap();
    assert_eq!(
        classify_using(six, Catalogue::bundled(), &Rules::default(), &profile)[0].rule,
        "profile.match"
    );
}

#[test]
fn utility_alone_never_earns_review_regardless_of_level() {
    let boots = r#"Item Class: Boots
Rarity: Magic
Noble Sabatons of the Dielectric
--------
Armour: 141
Evasion Rating: 128
Item Level: 71
{ Suffix Modifier "of the Dielectric" (Tier: 2) }
53(51-55)% reduced Shock duration on you"#;
    for level in [70, 71, 85, 100] {
        let item = boots.replace("Item Level: 71", &format!("Item Level: {level}"));
        assert_eq!(classify(&item)[0].action, Action::Vendor);
    }
    assert_eq!(
        classify(&boots.replace("53(", "53.5("))[0].action,
        Action::Invalid
    );
    assert_eq!(
        classify(&boots.replace("71", "1"))[0].action,
        Action::Invalid
    );
    assert_eq!(
        classify(include_str!("fixtures/levels.txt"))[0].action,
        Action::Vendor
    );
}

#[test]
fn ordinary_normal_items_vendor_unless_salvageable_or_protected() {
    let cap = "Item Class: Helmets\nRarity: Normal\nPlumed Cap\n--------\nEvasion Rating: 279\nItem Level: 80";
    let socketed = format!("{cap}\nSockets: S");
    assert_eq!(classify(cap)[0].action, Action::Vendor);
    assert_eq!(classify(&socketed)[0].action, Action::Salvage);
    for (from, to, action) in [
        (
            "prefer_salvage = true",
            "prefer_salvage = false",
            Action::Vendor,
        ),
        (
            "[general]",
            "[general]\ncrafting_bases=['Plumed Cap']",
            Action::Review,
        ),
    ] {
        let rules = Rules::parse(&include_str!("../config/rules.toml").replace(from, to)).unwrap();
        assert_eq!(
            classify_using(&socketed, Catalogue::bundled(), &rules, &Profile::default())[0].action,
            action
        );
    }
    for rarity in ["Unique", "Quest"] {
        assert_eq!(
            classify(&cap.replace("Normal", rarity))[0].action,
            Action::Review
        );
    }
}
