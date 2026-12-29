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
fn only_exact_defence_ties_can_round_either_way() {
    let gloves = r#"Item Class: Gloves
Rarity: Rare
Beast Knuckle
Grim Gloves
--------
Energy Shield: 58 (augmented)
Item Level: 74
{ Prefix Modifier "Smoking" (Tier: 7) }
Adds 8(6-8) to 12(10-13) Fire damage to Attacks
{ Prefix Modifier "Chalybeous" (Tier: 1) }
+121(105-124) to maximum Mana
{ Prefix Modifier "Bishop's" (Tier: 3) }
30(27-32)% increased Energy Shield
+26(26-32) to maximum Life
{ Suffix Modifier "of Enveloping" (Tier: 5) }
Gain 13(10-14) Mana per enemy killed"#;
    for (bonus, allowed) in [(29, 58..=58), (30, 58..=59), (31, 59..=59)] {
        for rating in 57..=60 {
            let text = gloves
                .replace("30(27", &format!("{bonus}(27"))
                .replace("Shield: 58", &format!("Shield: {rating}"));
            let expected = if allowed.contains(&rating) {
                Action::Disenchant
            } else {
                Action::Invalid
            };
            assert_eq!(classify(&text)[0].action, expected, "{bonus}%: {rating}");
        }
    }
}

#[test]
fn special_implicit_and_explicit_charm_protection() {
    let ring = "Item Class: Rings\nRarity: Normal\nUnset Ring\n--------\nItem Level: 70\n{ Implicit Modifier }\nGrants 1 additional Skill Slot";
    assert_eq!(classify(ring)[0].action, Action::Vendor);
    let useful = format!(
        "{}\n{{ Suffix Modifier \"of the Furnace\" (Tier: 4) }}\n+30(26-30)% to Fire Resistance",
        ring.replace("Normal\nUnset Ring", "Magic\nUnset Ring of the Furnace")
    );
    assert_eq!(classify(&useful)[0].rule, "general.skill_slot");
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
fn charm_properties_are_verified_before_profile_and_duration_checks() {
    let ruby = "Item Class: Charms\nRarity: Normal\nRuby Charm\n--------\nLasts 4 Seconds\nConsumes 20 of 40 Charges on use\nCurrently has 0 Charges\n+25% to Fire Resistance\nItem Level: 80\n{ Implicit Modifier }\nUsed when you take Fire damage from a Hit";
    let resist = Profile::parse(
        "[[review]]\nslot='charm'\nminimum={fire_resistance=25, elemental_resistance=25}",
    )
    .unwrap();
    assert_eq!(
        classify_using(ruby, Catalogue::bundled(), &Rules::default(), &resist)[0].rule,
        "profile.match"
    );
    assert_eq!(classify(ruby)[0].action, Action::Vendor);
    let charm = r#"Item Class: Charms
Rarity: Magic
Clinician's Silver Charm
--------
Lasts 4 (augmented) Seconds
Consumes 20 of 40 Charges on use
Currently has 0 Charges
Your speed is unaffected by Slows
Item Level: 80
{ Implicit Modifier }
Used when you are affected by a Slow
{ Prefix Modifier "Clinician's" (Tier: 2) }
34(31-35)% increased Duration"#;
    assert_eq!(classify(charm)[0].action, Action::Vendor);
    let better = charm
        .replace("Clinician's", "Experimenter's")
        .replace("Tier: 2", "Tier: 1")
        .replace("34(31-35)", "40(36-40)")
        .replace("Lasts 4 ", "Lasts 4.2 ");
    assert_eq!(classify(&better)[0].rule, "charm.performance");
    let profile =
        Profile::parse("[[review]]\nslot='charm'\nminimum={charm_duration_percent=31}").unwrap();
    let check =
        |text: &str| classify_using(text, Catalogue::bundled(), &Rules::default(), &profile);
    assert_eq!(check(charm)[0].rule, "profile.match");
    for bad in [
        charm.replace("Lasts 4 ", "Lasts 4.1 "),
        charm.replace("has 0", "has 41"),
        charm.replace("a Slow", "a Freeze"),
    ] {
        assert_eq!(check(&bad)[0].action, Action::Invalid);
    }
}

#[test]
fn charm_quality_counts_towards_displayed_and_profile_duration() {
    let charm = "Item Class: Charms
Rarity: Normal
Superior Sapphire Charm
--------
Quality: +7% (augmented)
Lasts 4.30 (augmented) Seconds
Consumes 20 of 40 Charges on use
Currently has 0 Charges
+25% to Cold Resistance
Item Level: 72
{ Implicit Modifier }
Used when you take Cold damage from a Hit";
    assert_eq!(classify(charm)[0].action, Action::Salvage);
    let profile =
        Profile::parse("[[review]]\nslot='charm'\nminimum={charm_duration_percent=7}").unwrap();
    let check =
        |text: &str| classify_using(text, Catalogue::bundled(), &Rules::default(), &profile);
    assert_eq!(check(charm)[0].rule, "profile.match");
    for bad in [
        charm.replace("4.30", "4.20"),
        charm.replace("4.30", "4.40"),
        charm.replace("20 of 40", "21 of 40"),
        charm.replace("Cold Resistance", "Fire Resistance"),
    ] {
        assert_eq!(check(&bad)[0].action, Action::Invalid);
    }
    let magic = include_str!("fixtures/queued.txt")
        .split("\n\n")
        .next()
        .unwrap()
        .replace("Lasts 3.90", "Quality: +5%\nLasts 4.10");
    assert_eq!(classify(&magic)[0].rule, "charm.performance");
}

#[test]
fn exceptional_life_and_resistance_can_make_a_full_magic_item_worth_reviewing() {
    let amulet = r#"Item Class: Amulets
Rarity: Magic
Athlete's Bloodstone Amulet of the Furnace
--------
Item Level: 67
{ Implicit Modifier }
+40(30-40) to maximum Life
{ Prefix Modifier "Athlete's" (Tier: 1) }
+149(140-159) to maximum Life
{ Suffix Modifier "of the Furnace" (Tier: 4) }
+30(26-30)% to Fire Resistance"#;
    assert_eq!(classify(amulet)[0].rule, "defence.combination");
    let weaker = amulet
        .replace("Athlete's", "Stalwart")
        .replace("Tier: 1", "Tier: 6")
        .replace("149(140-159)", "45(40-59)");
    assert_eq!(classify(&weaker)[0].action, Action::Vendor);
}

#[test]
fn runes_count_toward_properties_and_profile_but_do_not_force_review() {
    let helm = r#"Item Class: Helmets
Rarity: Magic
Oyster's Masked Greathelm of the Bear
--------
Armour: 430 (augmented)
Sockets: S
Item Level: 72
18% increased Armour, Evasion and Energy Shield (rune)
{ Prefix Modifier "Oyster's" (Tier: 6) }
8(6-13)% increased Armour
+9(7-10) to maximum Life
{ Suffix Modifier "of the Bear" (Tier: 6) }
+14(13-16) to Strength"#;
    assert_eq!(classify(helm)[0].action, Action::Salvage);
    for bad in [
        helm.replace("430", "429"),
        helm.replace("18%", "19%"),
        helm.replace("Sockets: S", ""),
        helm.replace("Armour, Evasion", "Strange, Evasion"),
    ] {
        assert_eq!(classify(&bad)[0].action, Action::Invalid);
    }
    let cap = "Item Class: Helmets\nRarity: Normal\nPlumed Cap\n--------\nEvasion Rating: 279\nItem Level: 80\nSockets: S\n{ Rune Modifier }\n+75 to maximum Life";
    let profile = Profile::parse("[[review]]\nslot='helmet'\nminimum={life=75}").unwrap();
    assert_eq!(classify(cap)[0].action, Action::Salvage);
    assert_eq!(
        classify_using(cap, Catalogue::bundled(), &Rules::default(), &profile)[0].rule,
        "profile.match"
    );
}

#[test]
fn attack_rate_uses_the_adjusted_whole_millisecond_interval() {
    let talisman = r#"Item Class: Talismans
Rarity: Rare
Storm Spirit
Ashbark Talisman
--------
Physical Damage: 79-153 (augmented)
Elemental Damage: 22-45 (fire), 1-24 (lightning)
Critical Hit Chance: 8.00%
Attacks per Second: 1.35 (augmented)
Item Level: 72
{ Implicit Modifier }
56(50-80)% increased Flammability Magnitude
{ Prefix Modifier "Consistent" (Tier: 5) }
+132(124-167) to Accuracy Rating
{ Prefix Modifier "Razor-sharp" (Tier: 3) }
Adds 28(21-32) to 46(36-54) Physical Damage
{ Prefix Modifier "Buzzing" (Tier: 9) }
Adds 1(1-2) to 24(17-25) Lightning Damage
{ Suffix Modifier "of the Skilled" (Tier: 2) }
30% reduced Attribute Requirements
{ Suffix Modifier "of the Locust" (Tier: 4) }
Leeches 6.73(6-6.9)% of Physical Damage as Life
{ Suffix Modifier "of Mastery" (Tier: 6) }
12(11-13)% increased Attack Speed"#;
    let result = &classify(talisman)[0];
    assert_eq!(result.action, Action::Disenchant);
    assert_eq!(result.stats.dps, Some(218.70));
    for speed in ["1.34", "1.36"] {
        assert_eq!(
            classify(&talisman.replace("1.35", speed))[0].action,
            Action::Invalid
        );
    }
}

#[test]
fn critical_chance_rounds_half_hundredths_to_even() {
    let bow = r#"Item Class: Bows
Rarity: Rare
Empyrean Rain
Greatbow
--------
Physical Damage: 33-68
Elemental Damage: 22-34 (fire), 1-3 (cold)
Critical Hit Chance: 7.34% (augmented)
Attacks per Second: 1.10
Item Level: 74
{ Implicit Modifier }
+20% to Maximum Quality
50% reduced Projectile Range
{ Prefix Modifier "Frosted" (Tier: 10) }
Adds 1(1-2) to 3(3-4) Cold Damage
{ Prefix Modifier "Flaming" (Tier: 6) }
Adds 22(20-24) to 34(32-37) Fire Damage
{ Suffix Modifier "of the Panther" (Tier: 4) }
+24(21-24) to Dexterity
{ Suffix Modifier "of Menace" (Tier: 6) }
13(10-16)% increased Critical Hit Chance"#;
    let result = &classify(bow)[0];
    assert_eq!(result.action, Action::Disenchant);
    assert_eq!(result.stats.dps, Some(88.55));
    for crit in ["7.33", "7.35"] {
        assert_eq!(
            classify(&bow.replace("7.34", crit))[0].action,
            Action::Invalid
        );
    }
    let other_tie = bow
        .replace("13(10-16)", "11(10-16)")
        .replace("7.34", "7.22");
    assert_eq!(classify(&other_tie)[0].action, Action::Disenchant);
}

#[test]
fn attack_runes_must_match_damage_and_exact_ties_can_round_down() {
    let bow = r#"Item Class: Bows
Rarity: Magic
Serrated Heavy Bow of Ire
--------
Physical Damage: 71-118 (augmented)
Critical Hit Chance: 5.00%
Attacks per Second: 1.15
Item Level: 71
{ Implicit Modifier }
Mark Skills have +1 to Limit
{ Prefix Modifier "Serrated" (Tier: 7) }
58(50-64)% increased Physical Damage
{ Suffix Modifier "of Ire" (Tier: 6) }
+11(10-11)% to Critical Damage Bonus"#;
    for hi in [117, 118, 119, 120] {
        let expected = if (118..=119).contains(&hi) {
            Action::Vendor
        } else {
            Action::Invalid
        };
        assert_eq!(
            classify(&bow.replace("71-118", &format!("71-{hi}")))[0].action,
            expected
        );
    }
    let rune = bow.replace(
        "Item Level: 71",
        "Sockets: S\nItem Level: 71\nAdds 1 to 30 Lightning Damage (rune)",
    );
    assert_eq!(classify(&rune)[0].action, Action::Invalid);
    let displayed = rune.replace(
        "Critical Hit Chance:",
        "Lightning Damage: 1-30\nCritical Hit Chance:",
    );
    assert_eq!(classify(&displayed)[0].action, Action::Salvage);
}

#[test]
fn rune_effects_match_the_slot_and_number_of_sockets() {
    let wand = "Item Class: Wands\nRarity: Normal\nSearing Wand\n--------\nSockets: S\nItem Level: 80\nGrants Skill: Level 16 Burning Effigy\n+75 to maximum Mana (rune)";
    assert_eq!(classify(wand)[0].action, Action::Salvage);
    assert_eq!(
        classify(&wand.replace("+75", "+76"))[0].action,
        Action::Invalid
    );
    let bow = "Item Class: Bows\nRarity: Normal\nHeavy Bow\n--------\nPhysical Damage: 63-99\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.15\nSockets: S S\nItem Level: 80\nAdds 18 to 24 Physical Damage (rune)\n{ Implicit Modifier }\nMark Skills have +1 to Limit";
    assert_eq!(classify(bow)[0].action, Action::Salvage);
    assert_eq!(
        classify(&bow.replace("S S\n", "S\n"))[0].action,
        Action::Invalid
    );
    let mace = "Item Class: One Hand Maces\nRarity: Normal\nKalguuran Forgehammer\n--------\nPhysical Damage: 33-55\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.45\nItem Level: 80\n{ Implicit Modifier }\nHas 3 Sockets";
    assert_eq!(classify(mace)[0].action, Action::Invalid);
    assert_eq!(
        classify(&mace.replace("Item Level:", "Sockets: S S S\nItem Level:"))[0].action,
        Action::Review
    );
}

#[test]
fn weapon_implicits_change_the_expected_damage_and_granted_skill() {
    let sword = "Item Class: One Hand Swords\nRarity: Normal\nCharred Shortsword\n--------\nPhysical Damage: 15-28\nFire Damage: 6-12\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.45\nItem Level: 75\n{ Implicit Modifier }\nIgnites you inflict deal Damage 20(15-25)% faster";
    assert_eq!(classify(sword)[0].action, Action::Vendor);
    assert_eq!(
        classify(&sword.replace("15-28\nFire Damage: 6-12", "22-41"))[0].action,
        Action::Invalid
    );
    let spear = "Item Class: Spears\nRarity: Normal\nStriking Spear\n--------\nPhysical Damage: 13-53\nLightning Damage: 13-53\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.55\nItem Level: 75\nGrants Skill: Spear Throw\n{ Implicit Modifier }\n+20 to Spirit";
    assert_eq!(classify(spear)[0].action, Action::Vendor);
    let two_hand = "Item Class: Two Hand Swords\nRarity: Normal\nBalanced Longsword\n--------\nPhysical Damage: 92-124\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.20\nItem Level: 80\nGrants Skill: Parry";
    assert_eq!(classify(two_hand)[0].action, Action::Vendor);
    let legacy =
        Rules::parse(&include_str!("../config/rules.toml").replace("review_by_value = true", ""))
            .unwrap();
    let magic = format!(
        "{}\n{{ Suffix Modifier \"of Ire\" (Tier: 6) }}\n+11(10-11)% to Critical Damage Bonus",
        two_hand.replace(
            "Normal\nBalanced Longsword",
            "Magic\nBalanced Longsword of Ire"
        )
    );
    assert_eq!(
        classify_using(&magic, Catalogue::bundled(), &legacy, &Profile::default())[0].rule,
        "protected.implicit"
    );
    assert_eq!(
        classify(&two_hand.replace("Grants Skill: Parry", ""))[0].action,
        Action::Invalid
    );
    let crossbow = "Item Class: Crossbows\nRarity: Normal\nCumbrous Crossbow\n--------\nPhysical Damage: 23-90\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.50\nReload Time: 0.90\nItem Level: 80\n{ Implicit Modifier }\n+1 to Ballista Totem Limit";
    assert_eq!(classify(crossbow)[0].action, Action::Vendor);
    let trap = "Item Class: Traps\nRarity: Normal\nBrazier Trap\n--------\nPhysical Damage: 14-24\nFire Damage: 7-12\nCritical Hit Chance: 10.00%\nAttacks per Second: 1.65\nItem Level: 80\nGrants Skill: Shrapnel Trap\n{ Implicit Modifier }\nIgnites you inflict spread to other Enemies that\nstay within 1.5 metres for 0.5 seconds";
    assert_eq!(classify(trap)[0].action, Action::Vendor);
    assert_eq!(
        classify(&trap.replace("1.5 metres", "1.6 metres"))[0].action,
        Action::Invalid
    );
    assert_eq!(
        classify(&crossbow.replace("0.90", "0.85"))[0].action,
        Action::Invalid
    );
}

#[test]
fn traps_require_both_the_implicit_and_the_bases_levelled_skill() {
    let trap = r#"Item Class: Traps
Rarity: Magic
Shocking Amphora Trap
--------
Physical Damage: 46-69
Lightning Damage: 1-145 (lightning)
Critical Hit Chance: 10.00%
Attacks per Second: 1.75
Sockets: S
Item Level: 73
--------
Grants Skill: Shrapnel Trap
Grants Skill: Level 16 Release Toxins
--------
{ Prefix Modifier "Shocking" (Tier: 4) }
Adds 1(1-8) to 145(117-149) Lightning Damage"#;
    let result = &classify(trap)[0];
    assert_eq!(result.rule, "weapon.performance");
    assert_eq!(result.stats.dps, Some(228.375));
    for bad in [
        trap.replace("Grants Skill: Shrapnel Trap\n", ""),
        trap.replace("Grants Skill: Level 16 Release Toxins\n", ""),
        trap.replace("Release Toxins", "Conduit"),
        trap.replace("Level 16", "Level 21"),
        trap.replace("Level 16 Release Toxins", "Shrapnel Trap"),
        trap.replace(
            "Release Toxins",
            "Release Toxins\nGrants Skill: Level 16 Release Toxins",
        ),
        trap.replace("46-69", "46-70"),
    ] {
        assert_eq!(classify(&bad)[0].action, Action::Invalid, "{bad}");
    }
    let plain = "Item Class: Traps\nRarity: Normal\nBasket Trap\n--------\nPhysical Damage: 6-9\nCritical Hit Chance: 10.00%\nAttacks per Second: 1.80\nItem Level: 73\nGrants Skill: Shrapnel Trap";
    assert_eq!(classify(plain)[0].action, Action::Vendor);
    let extra = format!("{plain}\nGrants Skill: Level 16 Release Toxins");
    assert_eq!(classify(&extra)[0].action, Action::Invalid);
}

#[test]
fn sceptres_accept_the_copied_skeletal_warrior_name() {
    let text = "Item Class: Sceptres\nRarity: Normal\nRattling Sceptre\n--------\nSpirit: 100\nItem Level: 73\nGrants Skill: Level 15 Skeletal Warrior Minion";
    assert_eq!(classify(text)[0].action, Action::Vendor);
    for bad in [
        text.replace("Rattling", "Wrath"),
        text.replace("Skeletal Warrior", "Skeletal Archer"),
        text.replace("Level 15", "Level 21"),
        text.replace("Spirit: 100", "Spirit: 101"),
        format!("{text}\nGrants Skill: Level 15 Skeletal Warrior Minion"),
    ] {
        assert_eq!(classify(&bad)[0].action, Action::Invalid);
    }
}

#[test]
fn all_attributes_contributes_to_individual_profile_minimums() {
    let amulet = "Item Class: Amulets\nRarity: Magic\nStellar Amulet of the Phantom\n--------\nItem Level: 80\n{ Implicit Modifier }\n+7(5-7) to all Attributes\n{ Suffix Modifier \"of the Phantom\" (Tier: 1) }\n+33(31-33) to Dexterity";
    let profile = Profile::parse(
        "[[review]]\nslot='amulet'\nminimum={dexterity=40,strength=7,intelligence=7}",
    )
    .unwrap();
    assert_eq!(classify(amulet)[0].action, Action::Vendor);
    assert_eq!(
        classify_using(amulet, Catalogue::bundled(), &Rules::default(), &profile)[0].rule,
        "profile.match"
    );
}

#[test]
fn paired_resistances_count_once_for_each_element() {
    let ring = "Item Class: Rings\nRarity: Normal\nTwo-Stone Ring\n--------\nItem Level: 80\n{ Implicit Modifier }\n+15(12-16)% to Cold and Lightning Resistances";
    for (threshold, expected) in [(30, Action::Review), (31, Action::Vendor)] {
        let profile = Profile::parse(&format!("[[review]]\nslot='ring'\nminimum={{cold_resistance=15,lightning_resistance=15,elemental_resistance={threshold}}}")).unwrap();
        assert_eq!(
            classify_using(ring, Catalogue::bundled(), &Rules::default(), &profile)[0].action,
            expected
        );
    }
}

#[test]
fn skill_levels_must_be_verified_and_the_granted_skill_alone_has_no_cutoff() {
    let quiver = r#"Item Class: Quivers
Rarity: Magic
Perforating Penetrating Quiver of the Archer
--------
Item Level: 66
{ Implicit Modifier }
+100% Surpassing chance to Pierce a target
{ Prefix Modifier "Perforating" (Tier: 4) }
30(26-30)% increased Damage with Bow Skills
{ Suffix Modifier "of the Archer" (Tier: 1) }
+1 to Level of all Projectile Skills"#;
    assert_eq!(classify(quiver)[0].rule, "general.skills");
    assert_eq!(
        classify(&quiver.replace("+1 to Level", "+5 to Level"))[0].action,
        Action::Invalid
    );
    let wand = include_str!("fixtures/copied.txt")
        .split("\n\n")
        .nth(3)
        .unwrap();
    assert_eq!(
        classify(&wand.replace("Level 14", "Level 16"))[0].action,
        Action::Salvage
    );
}

#[test]
fn rolled_belt_slots_are_bounded_and_cannot_repeat() {
    let belt = "Item Class: Belts\nRarity: Normal\nLinen Belt\n--------\nItem Level: 70\n{ Implicit Modifier }\n31(30-40)% increased Mana Recovery from Flasks";
    let slots = "\n{ Implicit Modifier }\nHas 2(1-2) Charm Slots";
    assert_eq!(
        classify(&format!(
            "{belt}\n{{ Implicit Modifier }}\nHas 1 Charm Slot"
        ))[0]
            .action,
        Action::Vendor
    );
    assert_eq!(
        classify(&format!("{belt}{slots}"))[0].action,
        Action::Vendor
    );
    assert_eq!(
        classify(&format!("{belt}{slots}{slots}"))[0].action,
        Action::Invalid
    );
    assert_eq!(
        classify(&format!("{belt}{slots}").replace("2(1-2)", "3(1-3)"))[0].action,
        Action::Invalid
    );
}

#[test]
fn stacked_life_runes_can_complement_elemental_mitigation() {
    let plate = r#"Item Class: Body Armours
Rarity: Magic
Reinforced Ornate Plate of Furring
--------
Armour: 625 (augmented)
Sockets: S S
Item Level: 70
+150 to maximum Life (rune)
{ Implicit Modifier }
Regenerate 1.55(1.5-2.5)% of maximum Life per second
{ Prefix Modifier "Reinforced" (Tier: 8) }
26(15-26)% increased Armour
{ Suffix Modifier "of Furring" (Tier: 2) }
+41(38-43)% of Armour also applies to Elemental Damage"#;
    assert_eq!(classify(plate)[0].rule, "armour.elemental");
    assert_eq!(
        classify(&plate.replace("S S\n", "S\n"))[0].action,
        Action::Invalid
    );
    assert_eq!(
        classify(&plate.replace("+150", "+75"))[0].action,
        Action::Salvage
    );
}

#[test]
fn innate_chaos_damage_is_verified_separately_from_physical_damage() {
    for (base, physical, chaos, crit) in [
        ("Cultist Bow", "22-37", "7-19", "6.50"),
        ("Adherent Bow", "35-59", "14-32", "5.00"),
        ("Fanatic Bow", "45-75", "28-64", "6.50"),
    ] {
        let bow = format!(
            "Item Class: Bows\nRarity: Normal\n{base}\n--------\nPhysical Damage: {physical}\nCritical Hit Chance: {crit}%\nAttacks per Second: 1.20\nItem Level: 80"
        );
        assert_eq!(classify(&bow)[0].action, Action::Invalid);
        let complete = format!("{bow}\nChaos Damage: {chaos} (chaos)");
        assert_eq!(classify(&complete)[0].action, Action::Vendor);
        for bad in [
            complete.replace(chaos, "1-2"),
            complete.replace(physical, "20-40"),
        ] {
            assert_eq!(classify(&bad)[0].action, Action::Invalid);
        }
    }
}

#[test]
fn innate_lightning_adds_to_local_rolls_without_reducing_physical_damage() {
    for (base, physical, high) in [
        ("Crackling", "6-23", 35),
        ("Arcing", "13-53", 75),
        ("Bolting", "23-93", 100),
    ] {
        let staff = format!(
            "Item Class: Quarterstaves\nRarity: Normal\n{base} Quarterstaff\n--------\nPhysical Damage: {physical}\nCritical Hit Chance: 10.00%\nAttacks per Second: 1.35\nItem Level: 80"
        );
        assert_eq!(classify(&staff)[0].action, Action::Invalid);
        let complete = format!("{staff}\nLightning Damage: 1-{high} (lightning)");
        assert_eq!(classify(&complete)[0].action, Action::Vendor);
        let with_rune = format!("{complete}\nSockets: S\nAdds 1 to 20 Lightning Damage (rune)");
        assert_eq!(classify(&with_rune)[0].action, Action::Invalid);
        let boosted = with_rune.replace(&format!("1-{high} "), &format!("2-{} ", high + 20));
        assert_eq!(classify(&boosted)[0].action, Action::Salvage);
    }
}

#[test]
fn non_displayed_implicit_effects_still_require_the_right_properties() {
    let trap = r#"Item Class: Traps
Rarity: Magic
Steady Medallion Trap
--------
Physical Damage: 34-56
Critical Hit Chance: 12.00%
Attacks per Second: 1.70
Sockets: S S
Item Level: 71
Grants Skill: Shrapnel Trap
{ Prefix Modifier "Steady" (Tier: 5) }
+191(168-236) to Accuracy Rating"#;
    assert_eq!(classify(trap)[0].action, Action::Salvage);
    assert_eq!(
        classify(&trap.replace("Shrapnel Trap", "Other Trap"))[0].action,
        Action::Invalid
    );
    let dagger = "Item Class: Daggers\nRarity: Normal\nHexed Blade\n--------\nPhysical Damage: 20-42\nCold Damage: 6-14 (cold)\nCritical Hit Chance: 17.50%\nAttacks per Second: 1.80\nItem Level: 75";
    assert_eq!(classify(dagger)[0].action, Action::Vendor);
    assert_eq!(
        classify(&dagger.replace("6-14", "7-14"))[0].action,
        Action::Invalid
    );
    let staff = "Item Class: Quarterstaves\nRarity: Normal\nSmooth Quarterstaff\n--------\nPhysical Damage: 57-78\nCritical Hit Chance: 0.00%\nAttacks per Second: 1.40\nItem Level: 65\n{ Implicit Modifier }\n50% increased Broken Stance Magnitude";
    assert_eq!(classify(staff)[0].action, Action::Vendor);
    assert_eq!(
        classify(&staff.replace("50%", "51%"))[0].action,
        Action::Invalid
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
fn top_rarity_supports_speed_with_added_damage_even_without_a_profile() {
    let gloves = r#"Item Class: Gloves
Rarity: Rare
Test Hands
Hardened Bracers
--------
Evasion Rating: 124
Item Level: 54
{ Prefix Modifier "Honed" (Tier: 6) }
Adds 6(4-6) to 9(8-11) Physical Damage to Attacks
{ Suffix Modifier "of Archaeology" (Tier: 1) }
18(15-18)% increased Rarity of Items found
{ Suffix Modifier "of Mastery" (Tier: 2) }
13(11-13)% increased Attack Speed"#;
    assert_eq!(classify(gloves)[0].rule, "attack.combination");
    let modest = gloves
        .replace("of Archaeology", "of Plunder")
        .replace("Tier: 1", "Tier: 3")
        .replace("18(15-18)", "9(6-10)");
    assert_eq!(classify(&modest)[0].action, Action::Disenchant);
}

#[test]
fn critical_rolls_count_for_attacks_global_stats_and_allies() {
    let quiver = r#"Item Class: Quivers
Rarity: Rare
Test Arrow
Penetrating Quiver
--------
Item Level: 85
{ Implicit Modifier }
+100% Surpassing chance to Pierce a target
{ Prefix Modifier "Acute" (Tier: 6) }
12(11-20)% increased Damage with Bow Skills
{ Suffix Modifier "of Unmaking" (Tier: 1) }
38(35-38)% increased Critical Hit Chance for Attacks
{ Suffix Modifier "of Destruction" (Tier: 1) }
39(35-39)% increased Critical Damage Bonus for Attack Damage"#;
    let sceptre = r#"Item Class: Sceptres
Rarity: Rare
Test Call
Rattling Sceptre
--------
Spirit: 120 (augmented)
Item Level: 85
Grants Skill: Level 17 Skeletal Warrior
{ Prefix Modifier "Lord's" (Tier: 8) }
20(20-26)% increased Spirit
{ Suffix Modifier "of Unmaking" (Tier: 1) }
Allies in your Presence have 38(35-38)% increased Critical Hit Chance
{ Suffix Modifier "of Destruction" (Tier: 1) }
Allies in your Presence have 39(35-39)% increased Critical Damage Bonus"#;
    let amulet = r#"Item Class: Amulets
Rarity: Rare
Test Pendant
Bloodstone Amulet
--------
Item Level: 85
{ Implicit Modifier }
+30(30-40) to maximum Life
{ Prefix Modifier "Beryl" (Tier: 13) }
+12(10-14) to maximum Mana
{ Suffix Modifier "of Unmaking" (Tier: 1) }
40(35-40)% increased Critical Hit Chance
{ Suffix Modifier "of Destruction" (Tier: 1) }
39(35-39)% increased Critical Damage Bonus"#;
    for pair in [quiver, sceptre, amulet] {
        let result = &classify(pair)[0];
        assert_eq!(result.rule, "general.combination", "{result:?}");
        let weaker = pair
            .replace("of Destruction\" (Tier: 1)", "of Fury\" (Tier: 3)")
            .replace("39(35-39)", "25(25-29)");
        assert_eq!(classify(&weaker)[0].action, Action::Disenchant);
    }
    let modest = sceptre
        .replace("of Unmaking\" (Tier: 1)", "of Ruin\" (Tier: 2)")
        .replace("38(35-38)", "34(30-34)")
        .replace("of Destruction\" (Tier: 1)", "of Fury\" (Tier: 3)")
        .replace("39(35-39)", "25(25-29)");
    assert_eq!(classify(&modest)[0].action, Action::Disenchant);
    let spirit = modest
        .replace("Lord's\" (Tier: 8)", "Prince's\" (Tier: 2)")
        .replace("20(20-26)", "60(56-60)")
        .replace("Spirit: 120", "Spirit: 160");
    assert_eq!(classify(&spirit)[0].rule, "general.combination");
    let caster = r#"Item Class: Amulets
Rarity: Magic
Incanter's Bloodstone Amulet of Prestidigitation
--------
Item Level: 85
{ Implicit Modifier }
+30(30-40) to maximum Life
{ Prefix Modifier "Incanter's" (Tier: 1) }
48(42-48)% increased Spell Damage
{ Suffix Modifier "of Prestidigitation" (Tier: 1) }
24(21-24)% increased Cast Speed"#;
    assert_eq!(classify(caster)[0].rule, "general.combination");
}

#[test]
fn complementary_spell_critical_rolls_require_a_consistent_granted_skill() {
    let wand = r#"Item Class: Wands
Rarity: Rare
Test Chant
Searing Wand
--------
Item Level: 80
Grants Skill: Level 16 Burning Effigy
{ Prefix Modifier "Beryl" (Tier: 11) }
+12(10-14) to maximum Mana
{ Suffix Modifier "of Unmaking" (Tier: 1) }
73(60-73)% increased Critical Hit Chance for Spells
{ Suffix Modifier "of Destruction" (Tier: 1) }
39(35-39)% increased Critical Spell Damage Bonus"#;
    assert_eq!(classify(wand)[0].rule, "general.combination");
    let staff = "Item Class: Staves\nRarity: Normal\nIcicle Staff\n--------\nItem Level: 80\nGrants Skill: Level 16 Firebolt";
    assert_eq!(classify(staff)[0].action, Action::Invalid);
    assert_eq!(
        classify(&staff.replace("Icicle", "Ashen"))[0].action,
        Action::Vendor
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
        classify(&boots.replace("Tier: 2", "Tier: 21"))[0].action,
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
