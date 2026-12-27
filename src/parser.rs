use crate::{Kind, Modifier, Stat};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Default)]
pub struct Item {
    pub class: String,
    pub rarity: String,
    pub name: String,
    pub base: Option<String>,
    pub level: Option<u8>,
    pub quality: Option<u8>,
    pub sockets: Option<usize>,
    pub damage: BTreeMap<String, (u32, u32)>,
    pub aps_hundredths: Option<u32>,
    pub critical_chance: Option<f64>,
    pub defences: BTreeMap<String, u32>,
    pub modifiers: Vec<Modifier>,
    pub issue: Option<&'static str>,
}

impl Item {
    pub fn count(&self, kind: Kind) -> usize {
        self.modifiers.iter().filter(|m| m.kind == kind).count()
    }

    pub fn dps(&self) -> Option<f64> {
        let aps = self.aps_hundredths?;
        if self.damage.is_empty() {
            return None;
        }
        let sum: u64 = self
            .damage
            .values()
            .map(|&(a, b)| u64::from(a) + u64::from(b))
            .sum();
        Some(sum as f64 * f64::from(aps) / 200.0)
    }

    fn property(&mut self, key: &str, value: &str) -> Option<()> {
        let value = value.strip_suffix(" (augmented)").unwrap_or(value);
        match key {
            "Item Level" => self.level = Some(value.parse::<u8>().ok().filter(|&n| n > 0)?),
            "Quality" => self.quality = Some(value.strip_suffix('%')?.parse().ok()?),
            "Sockets" => {
                let mut count = 0;
                for socket in value.split_whitespace() {
                    if socket != "S" {
                        return None;
                    }
                    count += 1;
                }
                self.sockets = Some(count);
            }
            "Attacks per Second" => {
                let (whole, frac) = value.split_once('.').unwrap_or((value, ""));
                if whole.is_empty() || frac.len() > 2 || !frac.bytes().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                let aps = format!("{whole}{frac:0<2}").parse::<u32>().ok()?;
                if !(1..=10000).contains(&aps) {
                    return None;
                }
                self.aps_hundredths = Some(aps);
            }
            "Physical Damage" | "Lightning Damage" | "Fire Damage" | "Cold Damage"
            | "Chaos Damage" => {
                let element = key.split_once(' ')?.0.to_lowercase();
                let suffix = format!(" ({element})");
                let (min, max) = value
                    .strip_suffix(&suffix)
                    .unwrap_or(value)
                    .split_once('-')?;
                let pair = (min.parse().ok()?, max.parse().ok()?);
                if pair.0 > pair.1 {
                    return None;
                }
                self.damage.insert(element, pair);
            }
            "Critical Hit Chance" => {
                let n = value.strip_suffix('%')?.parse::<f64>().ok()?;
                // Only ordinary low-roll attack weapons qualify for disposal.
                // Treat exceptional displayed critical chance as out of scope.
                if !(n > 0.0 && n <= 10.0) {
                    return None;
                }
                self.critical_chance = Some(n);
            }
            "Armour" | "Evasion Rating" | "Energy Shield" => {
                self.defences.insert(key.to_owned(), value.parse().ok()?);
            }
            "Requires" if valid_requirements(value) => (),
            _ => return None,
        }
        Some(())
    }

    fn read_body(&mut self, lines: &[&str]) -> Option<()> {
        let mut in_block = false;
        let mut seen = HashSet::new();
        let mut complete = true;
        for &line in lines {
            if separator(line) {
                in_block = false;
            } else if line.starts_with('{') {
                let modifier = Modifier::header(line);
                in_block = modifier.is_some();
                complete &= in_block;
                self.modifiers.extend(modifier);
            } else if in_block {
                let stat = Stat::parse(line);
                complete &= stat.is_some();
                self.modifiers.last_mut()?.stats.extend(stat);
            } else {
                complete &= line.split_once(": ").is_some_and(|(key, value)| {
                    seen.insert(key) && self.property(key, value).is_some()
                });
            }
        }
        self.level?;
        for modifier in &self.modifiers {
            if modifier.stats.is_empty()
                || (matches!(modifier.kind, Kind::Prefix | Kind::Suffix)
                    && (modifier.tier.is_none() || modifier.name.is_empty()))
            {
                return None;
            }
        }
        complete.then_some(())
    }

    fn magic_base(&self) -> Option<String> {
        let mut base = self.name.as_str();
        for m in &self.modifiers {
            base = match m.kind {
                Kind::Prefix => base.strip_prefix(&m.name)?.strip_prefix(' ')?,
                Kind::Suffix => base.strip_suffix(&m.name)?.strip_suffix(' ')?,
                _ => base,
            };
        }
        Some(base.to_owned())
    }
}

fn separator(line: &str) -> bool {
    line.len() >= 4 && line.bytes().all(|b| b == b'-')
}

fn valid_requirements(value: &str) -> bool {
    let mut keys = HashSet::new();
    value.split(", ").all(|entry| {
        let Some((left, right)) = entry.split_once(' ') else {
            return false;
        };
        if left == "Level" {
            keys.insert(left) && matches!(right.parse::<u16>(), Ok(1..=100))
        } else {
            matches!(right, "Str" | "Dex" | "Int")
                && keys.insert(right)
                && matches!(left.parse::<u16>(), Ok(1..=999))
        }
    })
}

pub(crate) fn special_state(text: &str) -> bool {
    text.split_whitespace().any(|word| {
        matches!(
            word.to_ascii_lowercase().as_str(),
            "corrupted"
                | "mirrored"
                | "unidentified"
                | "fractured"
                | "sanctified"
                | "crafted"
                | "veiled"
                | "essence"
                | "desecrated"
                | "split"
                | "synthesised"
        )
    })
}

fn parse_one(lines: &[&str]) -> Item {
    // Only trim a separate prose paragraph after the last item-like line.
    let last = lines
        .iter()
        .rposition(|s| {
            separator(s)
                || s.starts_with('{')
                || s.starts_with(['+', '-'])
                || s.starts_with(|c: char| c.is_ascii_digit())
                || s.starts_with("Adds ")
                || s.contains('%')
                || (s.contains(':') && !s.starts_with("Note:"))
                || special_state(s)
        })
        .unwrap_or(0);
    let lines: Vec<_> = lines
        .iter()
        .enumerate()
        .take_while(|(i, s)| *i <= last || !s.is_empty())
        .map(|(_, &s)| s)
        .filter(|s| !s.is_empty())
        .collect();
    let class = lines[0].trim_start_matches("Item Class:").trim();
    let rarity = lines
        .get(1)
        .and_then(|s| s.strip_prefix("Rarity: "))
        .unwrap_or("");
    let end = lines
        .iter()
        .position(|s| separator(s))
        .unwrap_or(lines.len());
    let names = lines.get(2..end).unwrap_or_default();
    let mut item = Item {
        class: class.into(),
        rarity: rarity.into(),
        name: names.first().copied().unwrap_or(class).into(),
        ..Item::default()
    };
    if class.is_empty()
        || rarity.is_empty()
        || names.is_empty()
        || names.len() > 2
        || item.read_body(&lines[end..]).is_none()
    {
        item.issue = Some("Incomplete or unrecognised item data");
    }
    item.base = match (rarity, names) {
        ("Magic", [_]) => item.magic_base(),
        ("Rare" | "Unique", [_, base]) | ("Normal", [base]) => Some((*base).to_owned()),
        _ => None,
    };
    if item.base.is_none() {
        item.issue = Some("Could not identify base from the item header and affixes");
    }
    item
}

pub fn parse(input: &str) -> Vec<Item> {
    let lines: Vec<_> = input
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .collect();
    let mut items = Vec::new();
    let mut start = None;
    for (i, line) in lines.iter().enumerate() {
        if line.starts_with("Item Class:") {
            if let Some(from) = start {
                items.push(parse_one(&lines[from..i]));
            }
            start = Some(i);
        }
    }
    if let Some(from) = start {
        items.push(parse_one(&lines[from..]));
    }
    items
}
