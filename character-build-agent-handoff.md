# Character build agent handoff: item review feedback

Keep the existing character profile, gear comparisons and pricing workflow. Carry each classification ID through your review and record the verdict locally. Feedback helps check the rules during replay. It never changes a live decision.

## Check the executable

Run `poe2-classifier feedback --help` and `poe2-classifier feedback-stats --help`. Older builds can report the same version. If either command is missing, use the release binary in the `poe2-classifier` checkout:

```sh
classifier="$PWD/target/release/poe2-classifier"
"$classifier" feedback --help
```

If the installed commands work, set `classifier=poe2-classifier` instead. Use the same account and `XDG_STATE_HOME` for classification and feedback.

## Keep IDs with the original copies

1. If your caller already classifies the batch, have it pass each original item text and its `id`, `action`, `rule` and `reasons` together. Otherwise run `"$classifier" --json < items.txt` once, keeping the usual `--profile` and `--rules` options when applicable. Leave history enabled.
2. The response is a JSON array in input order. Pair results with the input blocks before sorting or filtering. Check the count. Two copies of the same item get different IDs. Every new run creates new IDs.
3. Give `REVIEW` items the usual closer look. Use the current build and available market evidence. Keep `INVALID` items separate and check the diagnostic or recopy the item. Only `VENDOR`, `DISENCHANT` and `SALVAGE` recommend disposal. If you have no defensible verdict, leave the item pending. Flag any valuable item the classifier suggested discarding.
4. If an ID was lost, inspect `"$classifier" history --since 7d --rule review.unmatched` with the original rule. Match the exact occurrence. If you cannot distinguish repeated copies, skip the write and say why. Older entries without IDs cannot receive feedback.

## Record your conclusions

Always pass `--source ai` for your own assessments. Submit one JSON array for the whole batch. Replace the illustrative IDs and verdicts below. Eight items use eight objects in the same array.

```sh
"$classifier" feedback --stdin --source ai <<'JSON'
[
  {"id":"<original-id-1>","verdict":"DISENCHANT","review":"unnecessary","reason":"Only a mana roll stood out"},
  {"id":"<original-id-2>","verdict":"SALVAGE","review":"justified","reason":"Worth comparing before salvage"},
  {"id":"<original-id-3>","verdict":"SELL","review":"justified","price":10},
  {"id":"<original-id-4>","verdict":"EQUIP","reason":"Upgrade over the current item"}
]
JSON
```

- `verdict` is required. Choose `EQUIP`, `KEEP`, `CRAFT`, `SELL`, `SALVAGE`, `DISENCHANT` or `VENDOR`. `SELL` means a player trade. `REVIEW` is the classifier's action and cannot be a verdict.
- `review` is optional. Use `unnecessary` only when the local filter could safely have made the call. Use `justified` for genuine potential, even if you ultimately recommend disposal. Use `uncertain` when you can give a verdict but lack evidence about the filter. Omit it if you did not assess the review.
- `price` is an optional nonnegative number in Exalted Orbs. Omit unknown estimates. `reason` is an optional short explanation. Keep unrelated character details out of it.

Check the exit status and `Recorded feedback: N`. The command validates all rows before appending. For an unknown ID, check the original output, history warnings and state directory. A disk error can leave part of a batch written. Retrying the same rows preserves the counts. Report any recording failure separately from the item advice.

## Corrections and reporting

To correct your own advice, resubmit the same ID with `--source ai` and every field you want to keep. A player's explicit correction uses `--source user`. Never label your own inference as the player's correction.

```sh
"$classifier" feedback "$id" KEEP --review justified --source ai
"$classifier" feedback-stats --since 7d
```

The last user submission wins even if you send later AI feedback. Otherwise the last AI submission wins. A successful write confirms storage, not which verdict won. The report counts each original `REVIEW` with feedback once, using classification time. Valuable verdicts can overlap justified reviews. Uncertain and unlabelled reviews stay separate.

Use the CLI for writes. Leave `history.jsonl`, `feedback.jsonl`, thresholds and the player's build settings alone. If a pattern warrants a rule or profile change, bring examples and IDs back to the player for a separate decision.
