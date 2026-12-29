# poe2-classifier

Screen copied English Path of Exile 2 item descriptions locally. Each item gets one recommendation and a reason. `REVIEW` means keep it for a closer look. The tool has no clipboard, desktop, queue or game integration. It never acts on an item.

## Use

```sh
poe2-classifier < tests/fixtures/real.txt
poe2-classifier --json < items.txt
poe2-classifier --text "$ITEM"
poe2-classifier --profile examples/profile.toml --json < items.txt
```

You can also run `poe2-classifier`, paste text and press Ctrl+D on a new line. For scripts, pipe the text to stdin so it stays out of process arguments. Use English advanced modifier descriptions with affix names, tiers and rolls. Each `Item Class:` line starts a new item. Blank lines between items are optional.

```text
VENDOR · Crackling Greatbow of Acclaim · 92.95 raw DPS, no strong offensive combination [value.low]
REVIEW · Temple Tablet · Protected tablet [protected.tablet]
```

`--json` writes a single array to stdout in input order. Repeated items get repeated results. Input without item headers produces `[]` or empty text. With one item the response looks like this:

```json
[
  {
    "id": "01JH8K3M7X4D2ZWNT3S0EF9QBY",
    "name": "Crackling Greatbow of Acclaim",
    "base": "Greatbow",
    "action": "VENDOR",
    "rule": "value.low",
    "reasons": ["92.95 raw DPS, no strong offensive combination"],
    "stats": {
      "dps": 92.95,
      "prefixes": 1,
      "suffixes": 1,
      "open_prefixes": 0,
      "open_suffixes": 0
    }
  }
]
```

Branch on `action` and `rule`. Reason wording can change. `base`, DPS and available affix counts can be `null`. Counts describe the blocks parsed, even if a later check fails. `INVALID` means the classifier could not parse or verify the equipment. Keep it and check the reason before trying another copy. Only `VENDOR`, `DISENCHANT` and `SALVAGE` recommend disposal. Command errors such as an unreadable profile return a nonzero exit code. Diagnostics go to stderr.

For `protected.incomplete`, the reason identifies the first parsing problem. If a line caused it, the reason quotes that line and gives its number in the full input, counting from 1. Missing fields are named directly. If a stat is missing its modifier header, recopy the item with advanced modifier descriptions so the classifier can check affix names and tiers.

## Decision history

The CLI appends one JSON line per item to `$XDG_STATE_HOME/poe2-classifier/history.jsonl`, defaulting to `~/.local/state/poe2-classifier/history.jsonl`. It keeps all actions, repeated copies and malformed items with a header. Each line contains the item text, decision, Unix timestamp in seconds, package version, catalogue update time, and paths to any custom profile and rules. The log stays local. On Linux the CLI creates the directory and file with access restricted to your account.

Use `--no-history` for test runs or private input. Only pass item descriptions. Text inside an item block, including unrecognised lines, can be stored. If logging fails the CLI warns on stderr and still prints its recommendations. History grows until you move or remove the file.

```sh
poe2-classifier history --since 7d
poe2-classifier history --since 7d --rule review.unmatched
```

The first command counts actions and ranks `REVIEW` rules by frequency. Use a rule ID from that list in the second command to see the original items, reasons, log line numbers and classification IDs. `--since` accepts rolling windows in hours, days or weeks, such as `12h`, `7d` and `2w`. Omit it for all history. The report skips unreadable records with a warning and leaves the log intact.

Each classification gets a new `id` even for identical copies. The same ID appears in `--json` and history. Earlier records without IDs still work with `history` and `replay`. IDs from `--no-history` or failed writes have no corresponding record unless the write reached the log.

To test a change, copy `config/rules.toml`, adjust a threshold, then run:

```sh
poe2-classifier replay --since 7d --rules my-rules.toml
poe2-classifier replay --since 7d --rule review.unmatched --rules my-rules.toml --profile examples/profile.toml
```

Replay compares the logged decisions with the current classifier and catalogue. It prints each changed action with the item and both explanations, then shows the review count before and after. `--rule` filters by the original rule. Replay never appends to history or changes your settings.

The defaults are bundled rules and no profile. Pass your usual `--profile` if you want to keep those checks. Saved paths are labels only. Replay never loads a file named in the log.

Replay uses the corrected verdicts from `feedback-stats`. `Left REVIEW` counts reviews that became disposal recommendations. Replay counts `INVALID` separately and warns about valuable items that fail verification or get a disposal recommendation, including unchanged actions. The two fractions use the selected unnecessary reviews and the selected valuable items respectively. Check the items leaving `REVIEW`, especially those without feedback.

## Recording feedback

Use the ID from the original classification. Any logged action can receive feedback.

```sh
poe2-classifier feedback "$id" DISENCHANT --review unnecessary --reason 'Isolated mana roll'
poe2-classifier feedback "$id" SALVAGE --review justified
poe2-classifier feedback "$id" SELL --price 10
poe2-classifier feedback "$id" EQUIP
```

Choose `EQUIP`, `KEEP`, `CRAFT`, `SELL`, `SALVAGE`, `DISENCHANT` or `VENDOR`. `--price` is an optional nonnegative estimate in Exalted Orbs. `--review` records whether the classifier could have filtered the item locally (`unnecessary`), the item had genuine potential (`justified`), or there was insufficient evidence (`uncertain`). Omit it to leave the assessment blank.

For a batch, pipe one JSON array to `poe2-classifier feedback --stdin --source ai`. Replace the example IDs with the original IDs.

```json
[
  {"id":"01JH8K3M7X4D2ZWNT3S0EF9QBY","verdict":"DISENCHANT","review":"unnecessary","reason":"Isolated mana roll"},
  {"id":"01JH8K3M7X4D2ZWNT3S0EF9QBZ","verdict":"SELL","price":10}
]
```

The source defaults to `user`. Agents should always set `--source ai`. You can specify `source` per row. An explicit command source must agree with every supplied row source. Validation errors, including unknown IDs, reject the whole batch before writing.

Each submission appends a timestamped record to private `feedback.jsonl` beside `history.jsonl`. Submit the same ID again to correct it. The log retains every submission, including corrections and retries. Feedback never changes the screening rules.

### Feedback statistics

```sh
poe2-classifier feedback-stats --since 7d
```

The report counts each original `REVIEW` ID with feedback once. `--since` uses the classification date and accepts the same rolling windows as `history`. Omit it for all time. For each ID, the last user submission wins. If there are none, the last AI submission wins. Order is the order in the file. Corrections replace the entire verdict, so repeat any optional fields you want to keep.

All percentages use reviewed items with feedback as the denominator. The report separates `uncertain` from unlabelled reviews. `EQUIP`, `KEEP`, `CRAFT` and `SELL` count as valuable independently of the review assessment or price. A sale can also be a justified review.

The ranking uses the item class and original rule, with extra categories saved in history for some `review.unmatched` items. Rares with fewer than four explicit affixes get their own group because that check happens before roll limits. For other items an isolated roll means one explicit affix outside the ordinary weak limits. A hybrid counts once regardless of stat order.

The report groups isolated defence rolls by armour class. It combines jewellery classes for isolated mana and attack weapon classes for low DPS with one strong modifier. That weapon group requires a damage, speed or critical modifier and verified DPS at or below the original limit. The report skips malformed records with a warning and ignores feedback whose history is missing.

See the [character build agent handoff](character-build-agent-handoff.md) for batch integration and correction examples.

## What gets filtered

With the bundled `review_by_value = true`, verified ordinary gear defaults to `VENDOR` for normal and magic items and `DISENCHANT` for rares. Quality or ordinary sockets take priority for `SALVAGE`. Uniques stay in `REVIEW`. A full set of affixes, a lone utility roll or a particular item level cannot earn a review. These rules estimate usefulness without checking prices.

The classifier checks the base, class, affix counts, modifier eligibility, tiers, actual rolls and implicit effects. It looks for a profile match, a [protected crafting base](config/crafting-bases.txt), strong individual rolls and useful combinations. A hybrid counts once. Two desirable T1 or T2 affixes or three T3 or better qualify by default. [Slot rules](src/rules/value.rs) also check actual performance. Examples include:

- 90 life with 40% combined elemental resistance, or 75% combined elemental resistance. A T1 life prefix worth at least `exceptional_life` needs only 25% combined resistance.
- At least 14% attack speed and an added attack damage roll averaging at least 15 on gloves, quivers, rings or amulets. A T1 added attack roll can qualify on its own. Lower added damage also qualifies with T1 item rarity and T1 or T2 attack speed.
- 300 raw DPS on two-handed melee weapons and crossbows, or 220 on other attack weapons. Fast, high-critical weapons can qualify earlier.
- A pair of T1 or T2 critical chance and critical damage rolls for attacks, spells, global damage or allies in your presence.
- 15% cast speed with 30% more spell damage or 60% increased spell damage.

For the exceptional life or resistance crafting rule, magic items need a desirable T1 roll and room to add a useful affix. Rares need another reason for review. The configured crafting base list applies to both.

For boots, the default review rules cover:

- At least 30% movement speed.
- At least 25% movement speed with 80 life or 40% combined elemental resistance.
- At least 120 life and 50% combined elemental resistance.
- At least 75% combined elemental resistance and a free prefix for missing movement speed.
- At least 150 displayed energy shield and a free prefix for missing movement speed.

Paired and all-elemental resistances count for each listed element. Chaos stays separate. All Attributes contributes to Strength, Dexterity and Intelligence. Attack DPS uses the displayed damage averages and displayed attacks per second once. The parser accepts individual damage lines and combined `Elemental Damage` ranges tagged with `(fire)`, `(cold)` or `(lightning)`. A repeated element is invalid. Before disposal, simple local rolls must also agree with the displayed weapon properties.

When several bases share a name, exactly one variant must match the copied properties, implicit effects and affixes. A missing or ambiguous match produces `INVALID`.

The weapon checks include built-in chaos damage on bows and lightning damage on quarterstaves, even when the copy only shows them in the damage totals. Weapons with full elemental conversion and no physical damage line remain `INVALID`. Traps that grant a levelled skill need both `Shrapnel Trap` and the matching second skill. Sceptres accept the copied `Skeletal Warrior Minion` name for the catalogue's `Skeletal Warrior`.

Charms earn review for an extra use per refill, at least 205 Guard, or increased duration above `max_charm_duration_percent`. The classifier verifies the effect, trigger, duration, current charges, cost and capacity before checking the profile. Quality adds to the duration bonus for both the threshold and the profile. For example, a Sapphire Charm with 7% quality displays 4.30 seconds. A temporary resistance can satisfy a charm profile minimum.

Attribute requirements accept full names and abbreviations, with optional `(unmet)` or `(augmented)` markers. `Strength` and `Str` count as the same attribute for duplicate checks. An unmet requirement has no effect on the recommendation. The classifier checks granted skills against the base. Explicit bonuses get a separate check: +1 projectile level on quivers, +2 skill levels on other non-attack gear, +4 on attack weapons or +2 with at least 170 raw DPS.

Recognised rune effects contribute to profile and value checks. The classifier matches [supported effects](src/equipment.rs) to one or two runes for that slot and checks local damage and defences against the display. It accepts both adjacent integers for exact half points of physical damage or defence ratings. An unsupported rune, missing implicit or inconsistent display produces `INVALID`. A single `J` socket on a verified Bejewelled base contributes no salvage material. Rune values, sceptre Spirit and crossbow reload times use [Path of Building 2 base data](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/tree/3d6df1a6600976d50131baa5698e606f31e51db5/src/Data).

The classifier keeps unidentified, fractured and corrupted items, exceptional gear, passive jewels, tablets, Waystones, support gems, currency and quest items separate from ordinary gear. It recommends `REVIEW` for these. It recognises a final `Corrupted` section and reads Waystone properties and affix counts. Support gem descriptions are kept as text. An extra skill slot qualifies with 80 life or 30% combined elemental resistance.

The parser reads `Block chance: 26%` and `Block chance: 33% (augmented)` separately from the increased block prefix. The classifier checks the base's granted skill, defences and affixes. A T1 block prefix with life or elemental resistance gets `shield.combination`. The catalogue lacks base block chance, so the classifier reports the displayed percentage without recalculating it.

The parser accepts levels 1 through 100. The base and modifiers must be available at the item's level. For example, the level 13 Felt Cap in [levels.txt](tests/fixtures/levels.txt) has two T7 rolls and 103 evasion, matching 58 from the base plus 45 from the prefix.

### Legacy rules

Older custom files that omit `review_by_value` under `[disposal]` keep the previous policy, including `REVIEW` for invalid input. Set it to `true` to switch. Both modes use the same TOML schema, so leave the required numeric fields in place. The following limits apply only to the legacy policy. The classifier ignores `min_item_level` and `max_item_level` in both policies.

- `salvage_normal` and `prefer_salvage` together allow `SALVAGE` for plain normal armour, Foci and weapons with quality or ordinary sockets. The classifier checks the base properties or built-in caster skill. Implicits, explicit modifiers, jewel sockets, runes and protected crafting bases keep the item in review. Normal items never get `DISENCHANT` or `VENDOR`.
- The other checks apply only to unmatched items with both `allow_utility_rolls` and `allow_moderate_secondary` enabled. All general and profile protections still apply.
- Magic armour and jewellery can qualify with only modest attributes, mana, regeneration, stun threshold or weak life and defences. A low critical damage bonus on an amulet can also qualify. Magic quivers can have up to 30% projectile speed, 15% increased critical hit chance for attacks, 20 Dexterity or 20 mana per kill. Added damage, bow damage, attack speed and skill levels stay in review on quivers. These checks require [supported implicit effects](src/rules/screening.rs) and exclude T1 explicit modifiers.
- `[disposal.screening.attack]` compares magic and rare weapons with their unmodified base. Raw DPS must stay within both twice the base DPS and 150% of the usual class limit. Either prefixes or suffixes must be full. This check excludes attack speed, elemental scaling, stacked flat damage, added physical damage paired with physical scaling, T1 or T2 damage or critical rolls, and multiple T3 offensive rolls. It also recognises verified extra Impale extraction, Purify on kill and increased Mark effect.
- This second weapon check allows up to 35% increased critical chance. With `allow_base_critical`, a local bonus of up to 15% can push the displayed chance over the usual cap if the base started at or below it. Set `max_critical_over_base_percent = 0` to disable that exception. Omit `[disposal.screening.attack]` to keep the original attack limits.
- `[disposal.screening.rare]` checks rare armour without implicits when all prefixes or all suffixes are occupied. Each displayed defence, including quality, must be at most 170% of its base. The usual weak life, mana, elemental resistance and flat defence limits still apply. T1 rolls, T2 rolls with an open prefix, movement speed, chaos resistance, Spirit and damage bonuses keep the item in review.
- For rare wands and staves the same table allows at most 20% more spell damage, 80 total mana and 70% increased mana regeneration. Exposure effect up to 30% can qualify only with no spell damage. The skill and class limits in `[disposal.caster]` still apply. Cast speed, extra damage and critical rolls exclude a weapon from this check.

The [protected crafting bases](config/crafting-bases.txt) get `REVIEW` even with weak rolls. These names are a conservative selection of high-end bases, not a price list. To replace the list, set `crafting_bases = ["Freebooter Cap", "Warmonger Bow"]` under `[general]` in a custom rules file. Use exact catalogue names and include every base you want protected.

A single verified weak affix can qualify on magic equipment when the affixes explain the full item name. Rares require at least four affixes. The parser bounds requirements to levels 1 through 100 and attributes 1 through 999. It does not verify each requirement against the base.

The original checks run first:

- Attack weapons with weak rolls and low raw DPS. The default ceiling is 100 for bows, traps and ordinary one-handed weapons. `[disposal.attack]` overrides it for daggers (110), crossbows (150), spears and two-handed melee weapons (170). Removing this section restores the shared ceiling and keeps percentage damage and critical chance rolls for review.
- Attack weapons must match the displayed damage components, attack speed and critical chance. The classifier recognises basic Spear Throw, Parry and Shrapnel Trap grants, the Charged Dirk's lightning conversion, the Heavy Bow's mark limit, the Greatbow implicit, repeat chance on bows and an extra curse on quarterstaves. Other melee and bow implicits, extra skills and local critical chance paired with attack speed go to review. The default displayed critical chance limit is 10%, or 20% for daggers. `allow_base_critical` exempts an exact match to the base's own chance, such as 13% on a Sinister Quarterstaff. Set it to `false` for a strict display limit. `max_increased_critical_percent` separately caps the local bonus at 26%. A full magic Greatbow can qualify with strong attack speed and a weak flat damage prefix.
- Crossbows with Aimed Shot or a chance to double Merging projectiles need a matching `Reload Time`. Plain crossbows can omit it. The classifier checks the base time divided by the attack speed multiplier, rounded to hundredths. The [supported times](src/equipment.rs) come from [Path of Building 2](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/3d6df1a6600976d50131baa5698e606f31e51db5/src/Data/Bases/crossbow.lua). `--update` cannot refresh them. Other crossbow implicits and unverified times stay in review.
- Wands and staves with one matching built-in skill and no additional implicit. This includes skills without a damage type, such as Unleash on a Roaring Staff. Icicle Staff stays in review because the catalogue lists Firebolt alongside a cold skill tag. The default `[disposal.caster]` limits are skill level 15, 26% more spell damage and 12% cast speed on wands, or 37% and 18% on staves. Spell damage together with cast speed always gets review. The classifier checks the skill name and level range, without inferring an exact skill level from item level. Omit this section to keep all caster weapons for review.
- Ordinary boots, helmets, gloves and body armour with one or two defences, no implicit and no movement speed. Every displayed defence must agree with the base, local bonuses and quality. Hybrid percentage bonuses count towards both ratings. The classifier checks the total flat and percentage bonuses to each rating against the limits. It rounds once after applying quality, with exact halves rounded up. Different rounding or unsupported bonuses can send more items to review.
- The rings and amulets listed in [`low_value`](src/rules.rs), including weak flat attack damage rolls up to 15.
- Magic immunity charms for bleeding, freeze, shock, ignite, poison or stun. The trigger, displayed duration and charges must agree with the base and rolls. The classifier protects extra uses, T1 duration, strong suffixes and unsupported effects. A duration bonus up to 25% can qualify with an open suffix. Above 25%, disposal requires a T5 or weaker suffix and just one use per refill.

The [rules](src/rules.rs) check every explicit stat. Normally each affix must be T4 or weaker and pass the roll limits. With `allow_moderate_secondary`, one rare affix may instead be a moderate attribute, accuracy, stun threshold, regeneration or recharge roll, or a T2 or weaker on-kill or reduced ailment duration roll within its cap. Two such exceptions force review.

The defaults also screen items with isolated useful rolls. Profile matches and general review rules still take priority.

- `[disposal.isolated]` lets ordinary rare armour through with up to 129 life **or** 100 mana above the usual weak limits, alongside up to 34% total elemental resistance and at most 30% per element. If life and mana both stay within the weak limits, it allows up to 59% total elemental resistance. T1 life or mana and T1 or T2 resistances stay in review. Other stats, including local defences and added attack damage, must still pass their checks. Omit this section to restore the usual limits.
- `allow_utility_rolls` accepts verified light radius, up to 40 accuracy, reduced attribute requirements and physical leech even at high tiers. On attack weapons it also permits up to 4 life per hit at T2 or weaker and up to 16% critical damage bonus at T4 or weaker. A rare attack weapon can spend its one moderate secondary allowance on T3 or weaker accuracy up to 350 or T3 attack speed up to 13%, subject to `max_attack_speed`. Set `allow_utility_rolls` to `false` or omit it to disable these exceptions.

For example, [Gloom Urge](tests/fixtures/armour.txt) has 124 life, 32% total elemental resistance and no movement speed. It gets `DISENCHANT`. Pain Halo has a strong armour roll alongside resistance, and Apocalypse Paw combines life with T2 added lightning damage. Both get `REVIEW` even without a profile.

A qualifying weapon or armour piece with ordinary sockets or quality gets `SALVAGE` first. The remaining defaults are `DISENCHANT` for rares and `VENDOR` for magic items.

Everything else goes to `REVIEW`, including uniques, jewels, tablets, relics, currencies, waystones, league items, unsupported bases, unknown modifiers and special crafting states. Rare quivers, sceptres with `Spirit`, magic and rare Foci and resistance charms also stay in review.

The parser distinguishes ordinary `S` sockets from jewel sockets marked `J`. Jewel sockets, unidentified items and socketed runes always get `REVIEW`. Neither standalone `(rune)` lines nor `{ Rune Modifier }` blocks count as prefixes or suffixes.

Use complete copies and check recommendations before irreversible actions. A rare item cut off after four complete affixes can look exactly like a real four-affix rare. For example, removing Kraken Edge's last suffix leaves a valid description with four weak affixes.

## Profiles and thresholds

Without `--profile`, only general rules apply. Keep as many TOML files as you like and select one per invocation. Each `[[review]]` entry can only add a review reason. Every minimum in one entry must match. Multiple entries provide alternatives.

```toml
[[review]]
slot = "ring"
minimum = { life = 1, fire_resistance = 1, lightning_resistance = 17 }
```

See [the example profile](examples/profile.toml). Attack weapon slots are `bow`, `crossbow`, `mace`, `dagger`, `spear`, `sword`, `axe`, `claw`, `flail`, `quarterstaff`, `talisman` and `trap`. Other slots are `caster`, `quiver`, `shield`, `boots`, `helmet`, `gloves`, `body`, `ring`, `amulet`, `belt` and `charm`. Minimums accept positive numbers:

- `life`, `mana`, `strength`, `dexterity`, `intelligence`
- `fire_resistance`, `cold_resistance`, `lightning_resistance`, `elemental_resistance`, `chaos_resistance`
- `movement_speed`, `evasion` for displayed rating, `evasion_percent` for the percentage bonus
- `attack_speed`, `physical_percent`, `spell_damage`, `more_spell_damage`, `cast_speed`, `dps` for attack weapons only
- `charm_duration_percent` for the duration bonus on charms. The shared `max_charm_duration_percent` defaults to 35. Omitting it from a custom rules file keeps all charms for review.

Use percentage points, e.g. `25` for 25%. A profile can flag gear for comparison. It cannot calculate a build's actual damage or resistance after a swap.

To tune the shared rules, copy [config/rules.toml](config/rules.toml), change a value such as `magic = "DISENCHANT"`, then run:

```sh
poe2-classifier --rules my-rules.toml < tests/fixtures/real.txt
```

That change sends the 92.95 DPS Greatbow to `DISENCHANT`. Supply a complete rules file. `magic` and `rare` accept `VENDOR` or `DISENCHANT`. Set `prefer_salvage = false` to skip salvage. The compiled defaults remain unchanged.

## Data updates

```sh
poe2-classifier --data-version
poe2-classifier --update
```

The binary includes a format 4 snapshot of [RePoE base items](https://repoe-fork.github.io/poe2/base_items.json) and [modifiers](https://repoe-fork.github.io/poe2/mods.json) dated 24 December 2026. This format adds charm data, weapon critical chances, lightning conversion and granted skill names. Older local formats fall back to embedded data. See [source notice](data/NOTICE.txt). Only `--update` uses the network. It takes no classification options. It downloads both files over HTTPS, checks the schema, counts and reference entries, then replaces one file containing the data and version information. Failed downloads and validation errors leave the old file in place.

The local file is `$XDG_DATA_HOME/poe2-classifier/catalogue.json`, defaulting to `~/.local/share/poe2-classifier/catalogue.json`. A missing file uses the embedded copy. An invalid file also produces a warning. Classification never writes to the cache. New or changed definitions must still agree with the bundled data before disposal. New game content can require a reviewed snapshot and rules change.

## Build and test

Use a current stable Rust toolchain, a C compiler and CMake for the TLS dependency. On Linux:

```sh
cargo install --path . --locked
cargo test --locked
cargo test --locked --test sample -- --nocapture
```

`--locked` uses the versions in `Cargo.lock`. Cargo normally installs to `~/.cargo/bin/poe2-classifier`. An older executable earlier on `PATH` can still run when you type `poe2-classifier`. Use the full Cargo path to select this build explicitly. To build without installing, run `cargo build --release --locked`.

To refresh the embedded file for a release, run `--update` with `XDG_DATA_HOME` set to an empty temporary directory. Inspect `--data-version` using the same directory. Review data changes, copy its `poe2-classifier/catalogue.json` to `data/catalogue.json`, rebuild and rerun the tests. Check new labels manually before widening any disposal rule.

## Collected drops

The [sample tests](tests/sample.rs) replay seven collected descriptions from [queued.txt](tests/fixtures/queued.txt) and [copied.txt](tests/fixtures/copied.txt). At revision `adc7ff1`, the classifier sent all seven to review. With the new rules, both the default run and the example profile gave these recommendations:

| Action | Items | Reason |
|---|---|---|
| `VENDOR` | Clinician's Staunching Charm of the Apprentice | One use per refill despite the duration bonus |
| `VENDOR` | Smouldering Lazuli Ring | One T8 added fire damage prefix |
| `DISENCHANT` | Golem Hunger, Kraken Edge | 95.2 and 157.6 raw DPS respectively, weak damage rolls, no open prefixes |
| `SALVAGE` | Searing Wand of Victory | One T7 life-on-kill suffix and 10% quality |
| `REVIEW` | Hypnotic March | 160 energy shield and room for movement speed |
| `REVIEW` | Pandemonium Stone | Jewel |

The older sample keeps two real items and seven synthetic cases separate. Defaults filtered one of the two real items and three synthetic items. The example profile kept one more synthetic ring for review. These hand-labelled examples check for regressions. They cannot establish market value or predict how often future drops will need review.
