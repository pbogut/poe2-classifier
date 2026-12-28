use poe2_classifier::{Action, Catalogue, Profile, Rules, classify_using};

#[test]
fn collected_drops() {
    use Action::*;
    // These are screening judgements for specific copies, not verified prices.
    let batch = concat!(
        include_str!("fixtures/queued.txt"),
        "\n\n",
        include_str!("fixtures/copied.txt")
    );
    let labels = [
        ("Clinician's Staunching Charm of the Apprentice", Vendor),
        ("Pandemonium Stone", Review),
        ("Smouldering Lazuli Ring", Vendor),
        ("Golem Hunger", Disenchant),
        ("Hypnotic March", Review),
        ("Kraken Edge", Disenchant),
        ("Searing Wand of Victory", Salvage),
    ];
    let example = Profile::parse(include_str!("../examples/profile.toml")).unwrap();
    for (name, profile) in [
        ("default", Profile::default()),
        ("example profile", example),
    ] {
        let results = classify_using(batch, Catalogue::bundled(), &Rules::default(), &profile);
        assert_eq!(results.len(), labels.len());
        let mut filtered = 0;
        for (result, (item, expected)) in results.iter().zip(&labels) {
            assert_eq!(result.name, *item);
            assert_eq!(&result.action, expected, "{result:?}");
            filtered += usize::from(result.action != Review);
        }
        println!(
            "{name}, collected drops: {filtered} filtered, {} review",
            results.len() - filtered
        );
    }
}

#[test]
fn labelled_sample() {
    use Action::*;
    let (bow, tablet) = include_str!("fixtures/real.txt")
        .split_once("\n\n")
        .unwrap();
    let gloves = include_str!("fixtures/weak-gloves.txt");
    let socketed = gloves
        .replace("Ash Grip", "Rust Grip")
        .replace("Item Level:", "Sockets: S\nItem Level:");
    let unknown = gloves
        .replace("Ash Grip", "Mist Grip")
        .replace("Flea's", "Unknown");
    let boots = "Item Class: Boots
Rarity: Magic
Cheetah's Leatherplate Boots of the Whelpling
--------
Evasion Rating: 186
--------
Item Level: 65
--------
{ Prefix Modifier \"Cheetah's\" (Tier: 2) }
30% increased Movement Speed
{ Suffix Modifier \"of the Whelpling\" (Tier: 8) }
+8% to Fire Resistance";
    let cases = [
        (bow, Vendor, Vendor),
        (tablet, Review, Review),
        (gloves, Disenchant, Disenchant),
        (&socketed, Salvage, Salvage),
        (include_str!("fixtures/weak-ring.txt"), Disenchant, Review),
        (include_str!("fixtures/valuable-caster.txt"), Review, Review),
        (include_str!("fixtures/valuable-melee.txt"), Review, Review),
        (boots, Review, Review),
        (&unknown, Invalid, Invalid),
    ];
    let batch = cases.iter().map(|c| c.0).collect::<Vec<_>>().join("\n\n");
    let example = Profile::parse(include_str!("../examples/profile.toml")).unwrap();
    for (name, profile) in [
        ("default", Profile::default()),
        ("example profile", example),
    ] {
        let results = classify_using(&batch, Catalogue::bundled(), &Rules::default(), &profile);
        assert_eq!(results.len(), cases.len());
        for (subset, range) in [("real", 0..2), ("synthetic", 2..cases.len())] {
            let mut filtered = 0;
            let mut invalid = 0;
            let mut errors = 0;
            let count = range.len();
            for i in range {
                let expected = if name == "default" {
                    &cases[i].1
                } else {
                    &cases[i].2
                };
                let result = &results[i];
                invalid += usize::from(result.action == Invalid);
                filtered += usize::from(matches!(result.action, Vendor | Disenchant | Salvage));
                errors += usize::from(*expected == Review && result.action != Review);
                assert_eq!(&result.action, expected, "{result:?}");
            }
            println!(
                "{name}, {subset}: {filtered} filtered, {invalid} invalid, {} review, {errors} incorrect disposals",
                count - filtered - invalid
            );
        }
    }
}
