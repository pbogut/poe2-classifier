use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Prefix,
    Suffix,
    Implicit,
    Rune,
}

#[derive(Debug)]
pub struct Modifier {
    pub kind: Kind,
    pub name: String,
    pub tier: Option<u8>,
    pub tags: Vec<String>,
    pub stats: Vec<Stat>,
}

#[derive(Debug, PartialEq)]
pub struct Roll {
    pub value: f64,
    pub range: Option<(f64, f64)>,
}

#[derive(Debug)]
pub struct Stat {
    pub template: String,
    pub rolls: Vec<Roll>,
}

static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([+-]?\d+(?:\.\d+)?)(?:\(([+-]?\d+(?:\.\d+)?)-([+-]?\d+(?:\.\d+)?)\))?").unwrap()
});

impl Stat {
    pub(crate) fn template(text: &str) -> std::borrow::Cow<'_, str> {
        NUMBER.replace_all(text, "#")
    }

    pub(crate) fn has_range(text: &str) -> bool {
        NUMBER.captures_iter(text).any(|c| c.get(2).is_some())
    }

    pub(crate) fn valid_disposal_rolls(&self) -> bool {
        self.template == "# Life Regeneration per second"
            || self.rolls.iter().all(|r| r.value.fract() == 0.)
    }

    pub(crate) fn valid_precision(&self) -> bool {
        let scale = match self.template.as_str() {
            "Leeches #% of Physical Damage as Life"
            | "Leeches #% of Physical Damage as Mana"
            | "Leech #% of Physical Attack Damage as Life"
            | "Leech #% of Physical Attack Damage as Mana"
            | "Regenerate #% of maximum Life per second"
            | "Gains # Charges per Second"
            | "Flasks gain # charges per Second" => 100.,
            "# Life Regeneration per second"
            | "stay within # metres for # seconds"
            | "Allies in your Presence Regenerate # Life per second" => 10.,
            _ => 1.,
        };
        self.rolls
            .iter()
            .all(|r| (r.value * scale).round() / scale == r.value)
    }

    pub(crate) fn describe(&self) -> String {
        let mut parts = self.template.split('#');
        let mut text = parts.next().unwrap_or_default().to_owned();
        for (roll, part) in self.rolls.iter().zip(parts) {
            text.push_str(&roll.value.to_string());
            text.push_str(part);
        }
        text
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut rolls = Vec::new();
        for captures in NUMBER.captures_iter(text) {
            let value: f64 = captures[1].parse().ok()?;
            if !value.is_finite() {
                return None;
            }
            let range = if captures.get(2).is_some() {
                let min: f64 = captures[2].parse().ok()?;
                let max: f64 = captures[3].parse().ok()?;
                if !min.is_finite() || !max.is_finite() {
                    return None;
                }
                // Reduced effects can display the higher endpoint first.
                let (min, max) = (min.min(max), min.max(max));
                if !(min..=max).contains(&value) {
                    return None;
                }
                Some((min, max))
            } else {
                None
            };
            rolls.push(Roll { value, range });
        }
        Some(Self {
            template: Self::template(text).into_owned(),
            rolls,
        })
    }
}

impl Modifier {
    pub(crate) fn header(line: &str) -> Option<Self> {
        static HEADER: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"^\{\s*(Fractured )?(Prefix|Suffix|Implicit|Rune) Modifier(?: "([^"]+)")?(?: \(Tier: ([1-9][0-9]?)\))?(?: [—–-] ([\w ,]+))?\s*\}$"#).unwrap()
        });
        let fields = HEADER.captures(line)?;
        let kind = match &fields[2] {
            "Prefix" => Kind::Prefix,
            "Suffix" => Kind::Suffix,
            "Implicit" => Kind::Implicit,
            "Rune" => Kind::Rune,
            _ => return None,
        };
        let mut tags = fields.get(5).map_or_else(Vec::new, |v| {
            v.as_str().split(',').map(|s| s.trim().to_owned()).collect()
        });
        if fields.get(1).is_some() {
            if !matches!(kind, Kind::Prefix | Kind::Suffix) {
                return None;
            }
            tags.push("Fractured".into());
        }
        Some(Self {
            kind,
            name: fields.get(3).map_or("", |v| v.as_str()).to_owned(),
            tier: fields.get(4).and_then(|v| v.as_str().parse().ok()),
            tags,
            stats: vec![],
        })
    }
}
