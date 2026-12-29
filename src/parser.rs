use crate::{Kind, Modifier, Stat};
use std::collections::{BTreeMap, HashSet};

const QUIVER_FOOTER: &str = "Can only be equipped if you are wielding a Bow.";
const WAYSTONE_FOOTER: &str =
    "Can be used in a Map Device, allowing you to enter a Map. Waystones can only be used once.";

#[derive(Debug, Default)]
pub struct Item {
    /// Original lines consumed for this item, excluding surrounding prose.
    pub text: String,
    pub class: String,
    pub rarity: String,
    pub name: String,
    pub base: Option<String>,
    pub unidentified: bool,
    pub corrupted: bool,
    pub level: Option<u8>,
    pub quality: Option<u8>,
    pub sockets: Option<usize>,
    pub has_jewel_socket: bool,
    pub damage: BTreeMap<String, (u32, u32)>,
    pub aps_hundredths: Option<u32>,
    pub reload_hundredths: Option<u32>,
    pub critical_chance: Option<f64>,
    pub block_chance: Option<u8>,
    pub spirit: Option<u32>,
    pub granted_skill: Option<String>,
    pub additional_skill: Option<String>,
    pub defences: BTreeMap<String, u32>,
    pub modifiers: Vec<Modifier>,
    pub issue: Option<String>,
    pub(crate) charm: crate::charm::Display,
}

#[derive(Clone, Copy)]
struct Line<'a> {
    number: usize,
    text: &'a str,
}

impl Line<'_> {
    fn error(self, reason: &str) -> String {
        format!("{reason} on line {}: {:?}", self.number, self.text)
    }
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
        if key == "Requires" {
            return valid_requirements(value).then_some(());
        }
        let value = value.strip_suffix(" (augmented)").unwrap_or(value);
        if self.class == "Waystones" {
            match key {
                "Monster Level" => return matches!(value.parse::<u8>(), Ok(1..=100)).then_some(()),
                "Revives Available" => return value.parse::<u8>().ok().map(|_| ()),
                "Item Rarity"
                | "Pack Size"
                | "Monster Rarity"
                | "Monster Effectiveness"
                | "Waystone Drop Chance" => {
                    return value.strip_suffix('%')?.parse::<u16>().ok().map(|_| ());
                }
                _ => (),
            }
        }
        match key {
            "Item Level" => {
                self.level = Some(value.parse::<u8>().ok().filter(|n| (1..=100).contains(n))?)
            }
            "Quality" => self.quality = Some(value.strip_suffix('%')?.parse().ok()?),
            "Sockets" => {
                let mut count = 0;
                let mut jewel = false;
                for socket in value.split_whitespace() {
                    match socket {
                        "S" => (),
                        "J" => jewel = true,
                        _ => return None,
                    }
                    count += 1;
                }
                self.sockets = Some(count);
                self.has_jewel_socket = jewel;
            }
            "Attacks per Second" | "Reload Time" => {
                let (whole, frac) = value.split_once('.').unwrap_or((value, ""));
                if whole.is_empty() || frac.len() > 2 || !frac.bytes().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                let hundredths = format!("{whole}{frac:0<2}").parse::<u32>().ok()?;
                if !(1..=10000).contains(&hundredths) {
                    return None;
                }
                if key == "Reload Time" {
                    if self.class != "Crossbows" && self.class != "Crossbow" {
                        return None;
                    }
                    self.reload_hundredths = Some(hundredths);
                } else {
                    self.aps_hundredths = Some(hundredths);
                }
            }
            "Physical Damage" | "Lightning Damage" | "Fire Damage" | "Cold Damage"
            | "Chaos Damage" => {
                let element = key.split_once(' ')?.0.to_lowercase();
                let suffix = format!(" ({element})");
                if self.damage.contains_key(&element) {
                    return None;
                }
                let pair = damage_range(value.strip_suffix(&suffix).unwrap_or(value))?;
                self.damage.insert(element, pair);
            }
            "Elemental Damage" => {
                // Commit the line as a unit so a bad component cannot leave partial damage.
                let mut damage = self.damage.clone();
                for component in value.split(", ") {
                    let (range, element) = component.strip_suffix(')')?.split_once(" (")?;
                    if !matches!(element, "fire" | "cold" | "lightning")
                        || damage
                            .insert(element.to_owned(), damage_range(range)?)
                            .is_some()
                    {
                        return None;
                    }
                }
                self.damage = damage;
            }
            "Critical Hit Chance" => {
                let n = value.strip_suffix('%')?.parse::<f64>().ok()?;
                if !(0.0..=100.0).contains(&n) {
                    return None;
                }
                self.critical_chance = Some(n);
            }
            "Block chance" => {
                let percent = value.strip_suffix('%')?;
                if !percent.bytes().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                self.block_chance = Some(
                    percent
                        .parse::<u8>()
                        .ok()
                        .filter(|n| (1..=100).contains(n))?,
                );
            }
            "Spirit" if matches!(self.class.as_str(), "Sceptres" | "Sceptre") => {
                self.spirit = Some(value.parse::<u32>().ok().filter(|n| *n > 0)?);
            }
            "Grants Skill" => {
                let name = if let Some(rest) = value.strip_prefix("Level ") {
                    let (level, name) = rest.split_once(' ')?;
                    level.parse::<u8>().ok().filter(|&n| n > 0)?;
                    name
                } else {
                    value
                };
                if name == "Level" || !name.starts_with(char::is_alphabetic) {
                    return None;
                }
                if self.granted_skill.is_none() {
                    self.granted_skill = Some(value.to_owned());
                } else {
                    self.additional_skill = Some(value.to_owned());
                }
            }
            "Armour" | "Evasion Rating" | "Energy Shield" => {
                self.defences.insert(key.to_owned(), value.parse().ok()?);
            }
            _ => return None,
        }
        Some(())
    }

    fn read_body(&mut self, lines: &[Line<'_>]) {
        let mut header: Option<Line<'_>> = None;
        let mut seen = HashSet::new();
        for &line in lines {
            let text = line.text;
            if self.class == "Jewels"
                && text == "Place into an allocated Jewel Socket on the Passive Skill Tree."
            {
                continue;
            }
            if text == "Fractured Item"
                && header.is_none()
                && self
                    .modifiers
                    .iter()
                    .any(|m| m.tags.iter().any(|tag| tag == "Fractured"))
            {
                continue;
            }
            let divider = separator(text);
            if divider || text.starts_with('{') {
                if let Some(previous) = header.take() {
                    self.check_block(previous);
                }
                if divider {
                    continue;
                }
                if let Some(modifier) = Modifier::header(text) {
                    if matches!(modifier.kind, Kind::Prefix | Kind::Suffix)
                        && (modifier.tier.is_none() || modifier.name.is_empty())
                    {
                        self.issue
                            .get_or_insert_with(|| line.error("Missing modifier name or tier"));
                    }
                    self.modifiers.push(modifier);
                    header = Some(line);
                } else {
                    self.issue
                        .get_or_insert_with(|| line.error("Unrecognised modifier header"));
                }
                continue;
            }
            // A rune suffix can start a standalone effect even without a divider.
            let rune = text.strip_suffix(" (rune)");
            if let Some(previous) = header
                && rune.is_some()
                && self.modifiers.last().unwrap().kind != Kind::Rune
            {
                self.check_block(previous);
                header = None;
            }
            // Keep the first diagnostic but still count later modifier blocks.
            let problem = if header.is_some() {
                match Stat::parse(rune.unwrap_or(text)) {
                    Some(stat) => {
                        self.modifiers.last_mut().unwrap().stats.push(stat);
                        continue;
                    }
                    None => "Invalid modifier roll or range",
                }
            } else if let Some(effect) = rune {
                if let Some(stat) = Stat::parse(effect) {
                    self.modifiers.push(Modifier {
                        kind: Kind::Rune,
                        name: String::new(),
                        tier: None,
                        tags: vec![],
                        stats: vec![stat],
                    });
                    continue;
                }
                "Invalid rune roll or range"
            } else if matches!(self.class.as_str(), "Quivers" | "Quiver") && text == QUIVER_FOOTER
                || self.class == "Waystones" && text == WAYSTONE_FOOTER
            {
                continue;
            } else if let Some((key, value)) = text.split_once(": ") {
                let second_grant = key == "Grants Skill"
                    && matches!(self.class.as_str(), "Traps" | "TrapTool")
                    && self.granted_skill.as_deref() == Some("Shrapnel Trap")
                    && self.additional_skill.is_none()
                    && value.starts_with("Level ");
                if !seen.insert(key) && !second_grant {
                    "Duplicate item property"
                } else if self.property(key, value).is_none() {
                    "Invalid or unsupported item property"
                } else {
                    continue;
                }
            } else if self.class == "Charms" && self.charm.read(text).is_some() {
                continue;
            } else if self.class == "Charms" && text.ends_with(" Resistance") {
                "Invalid or duplicate charm effect"
            } else if crate::catalogue::looks_like_stat(text) {
                "Missing modifier header (recopy with advanced modifier descriptions)"
            } else if self.class == "Charms" {
                "Invalid or unsupported charm property"
            } else {
                "Unrecognised item line"
            };
            self.issue.get_or_insert_with(|| line.error(problem));
        }
        if let Some(previous) = header {
            self.check_block(previous);
        }
        if self.level.is_none() {
            self.issue
                .get_or_insert_with(|| "Missing Item Level".into());
        }
    }

    fn check_block(&mut self, header: Line<'_>) {
        if self.modifiers.last().is_some_and(|m| m.stats.is_empty()) {
            self.issue
                .get_or_insert_with(|| header.error("No stats for modifier"));
        }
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

fn damage_range(value: &str) -> Option<(u32, u32)> {
    let (min, max) = value.split_once('-')?;
    let pair = (min.parse().ok()?, max.parse().ok()?);
    (pair.0 <= pair.1).then_some(pair)
}

fn valid_requirements(value: &str) -> bool {
    let mut keys = HashSet::new();
    value.split(", ").all(|entry| {
        let Some((left, right)) = entry.split_once(' ') else {
            return false;
        };
        if left == "Level" {
            let right = right.strip_suffix(" (unmet)").unwrap_or(right);
            keys.insert(left) && matches!(right.parse::<u16>(), Ok(1..=100))
        } else {
            let right = right
                .strip_prefix("(unmet) ")
                .or_else(|| right.strip_prefix("(augmented) "))
                .unwrap_or(right);
            let attribute = match right {
                "Str" | "Strength" => "Str",
                "Dex" | "Dexterity" => "Dex",
                "Int" | "Intelligence" => "Int",
                _ => return false,
            };
            keys.insert(attribute) && matches!(left.parse::<u16>(), Ok(1..=999))
        }
    })
}

fn unidentified(line: &str) -> bool {
    line == "Unidentified"
        || line
            .strip_prefix("Unidentified (Tier ")
            .and_then(|s| s.strip_suffix(')'))
            .is_some_and(|tier| {
                tier.bytes().all(|c| c.is_ascii_digit()) && matches!(tier.parse::<u8>(), Ok(1..))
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

fn parse_one(raw: &[&str], offset: usize) -> Item {
    let lines: Vec<_> = raw.iter().map(|line| line.trim()).collect();
    let class = lines[0].trim_start_matches("Item Class:").trim();
    // Only trim a separate prose paragraph after the last item-like line.
    let first_gap = lines
        .iter()
        .position(|s| s.is_empty())
        .unwrap_or(lines.len());
    let last = lines
        .iter()
        .enumerate()
        .rposition(|(i, s)| {
            i < first_gap
                || separator(s)
                || s.starts_with('{')
                || s.starts_with(['+', '-'])
                || s.starts_with(|c: char| c.is_ascii_digit())
                || s.starts_with("Adds ")
                || s.ends_with(" (rune)")
                || *s == QUIVER_FOOTER
                || (class == "Charms" && crate::charm::property_line(s))
                || s.contains('%')
                || (s.contains(':') && !s.starts_with("Note:"))
                || special_state(s)
                || (!s.is_empty() && crate::catalogue::looks_like_stat(s))
        })
        .unwrap_or(0);
    let lines: Vec<_> = lines
        .iter()
        .enumerate()
        .take_while(|(i, s)| *i <= last || !s.is_empty())
        .filter(|(_, s)| !s.is_empty())
        .map(|(i, &text)| Line {
            number: offset + i + 1,
            text,
        })
        .collect();
    let rarity = lines
        .get(1)
        .and_then(|s| s.text.strip_prefix("Rarity: "))
        .unwrap_or("");
    let end = lines
        .iter()
        .position(|s| separator(s.text))
        .unwrap_or(lines.len());
    let names = lines.get(2..end).unwrap_or_default();
    let mut item = Item {
        // Line numbers include gaps. Preserve the original spacing and CRLF for replay.
        text: raw[..lines.last().unwrap().number - offset].concat(),
        class: class.into(),
        rarity: rarity.into(),
        name: names.first().map_or(class, |s| s.text).into(),
        ..Item::default()
    };
    item.issue = if class.is_empty() {
        Some(lines[0].error("Missing item class"))
    } else if rarity.is_empty() {
        Some(match lines.get(1) {
            Some(line) => line.error("Expected Rarity"),
            None => format!("Missing Rarity after line {}", lines[0].number),
        })
    } else if names.is_empty() {
        Some(format!("Missing item name after line {}", lines[1].number))
    } else if names.len() > 2 {
        Some(names[2].error("Unexpected item header"))
    } else {
        None
    };
    // Support gem descriptions are prose, without equipment levels or affixes.
    if class == "Support Gems" && rarity == "Gem" {
        return item;
    }
    let mut body = &lines[end..];
    if let [rest @ .., divider, last] = body
        && last.text == "Corrupted"
        && separator(divider.text)
    {
        item.corrupted = true;
        body = rest;
    }
    if let Some((last, rest)) = body.split_last()
        && unidentified(last.text)
    {
        item.unidentified = true;
        body = rest;
    }
    item.read_body(body);
    item.base = match (rarity, names) {
        ("Rare", [base]) if item.unidentified => Some(base.text.to_owned()),
        ("Magic", [_]) => item.magic_base(),
        ("Normal", [base]) if item.quality.unwrap_or(0) > 0 => Some(
            base.text
                .strip_prefix("Superior ")
                .unwrap_or(base.text)
                .to_owned(),
        ),
        ("Rare" | "Unique", [_, base]) | ("Normal", [base]) => Some(base.text.to_owned()),
        _ => None,
    };
    if item.base.is_none() && item.issue.is_none() {
        item.issue = Some(names[0].error("Could not identify base from name and affixes"));
    }
    item
}

pub fn parse(input: &str) -> Vec<Item> {
    let lines: Vec<_> = input
        .trim_start_matches('\u{feff}')
        .split_inclusive('\n')
        .collect();
    let mut items = Vec::new();
    let mut start = None;
    for (i, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("Item Class:") {
            if let Some(from) = start {
                items.push(parse_one(&lines[from..i], from));
            }
            start = Some(i);
        }
    }
    if let Some(from) = start {
        items.push(parse_one(&lines[from..], from));
    }
    items
}
