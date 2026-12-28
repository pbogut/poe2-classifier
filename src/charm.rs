use crate::{Catalogue, Item, Kind};

// Keep even malformed or repeated properties after a blank line for validation.
pub(crate) fn property_line(line: &str) -> bool {
    [
        "Lasts ",
        "Consumes ",
        "Currently has ",
        "Grants Immunity to ",
        "Used when ",
    ]
    .iter()
    .any(|prefix| line.starts_with(prefix))
}

#[derive(Debug, Default)]
pub(crate) struct Display {
    seconds: Option<f64>,
    cost_and_capacity: Option<(u32, u32)>,
    current: Option<u32>,
    effect: Option<String>,
}

fn resistance(line: &str) -> bool {
    let Some((amount, element)) = line
        .strip_prefix('+')
        .and_then(|s| s.strip_suffix(" Resistance"))
        .and_then(|s| s.split_once("% to "))
    else {
        return false;
    };
    matches!(element, "Fire" | "Cold" | "Lightning" | "Chaos")
        && amount.bytes().all(|c| c.is_ascii_digit())
        && matches!(amount.parse::<u8>(), Ok(1..=100))
}

impl Display {
    pub fn read(&mut self, line: &str) -> Option<()> {
        fn amount(s: &str) -> &str {
            s.strip_suffix(" (augmented)").unwrap_or(s)
        }
        if let Some(s) = line.strip_prefix("Lasts ") {
            let seconds = amount(s.strip_suffix(" Seconds")?).parse::<f64>().ok()?;
            if !seconds.is_finite() || seconds <= 0. || self.seconds.replace(seconds).is_some() {
                return None;
            }
        } else if let Some(s) = line.strip_prefix("Consumes ") {
            let (used, max) = s.strip_suffix(" Charges on use")?.split_once(" of ")?;
            let pair = (amount(used).parse().ok()?, amount(max).parse().ok()?);
            if self.cost_and_capacity.replace(pair).is_some() {
                return None;
            }
        } else if let Some(s) = line.strip_prefix("Currently has ") {
            let n = s.strip_suffix(" Charges")?.parse().ok()?;
            if self.current.replace(n).is_some() {
                return None;
            }
        } else if line.starts_with("Grants Immunity to ") || resistance(line) {
            if self.effect.replace(line.to_owned()).is_some() {
                return None;
            }
        } else if line
            != "Used automatically when condition is met. Can only hold charges while in belt. Refill at Wells or by killing monsters."
        {
            return None;
        }
        Some(())
    }

    // Called after catalogue checks for the base, trigger, affixes, tiers and rolls.
    pub fn weak(&self, item: &Item, max_duration_percent: u16) -> Option<String> {
        let expected = match item.base.as_deref()? {
            "Staunching Charm" => "Bleeding",
            "Thawing Charm" => "Freeze",
            "Antidote Charm" => "Poison",
            "Dousing Charm" => "Ignite",
            "Grounding Charm" => "Shock",
            "Stone Charm" => "Stun",
            _ => return None,
        };
        if self
            .effect
            .as_deref()?
            .strip_prefix("Grants Immunity to ")?
            != expected
            || item.rarity != "Magic"
            || item.quality.is_some()
            || item.sockets.is_some()
        {
            return None;
        }
        let base = &Catalogue::bundled().base(item)?.properties;
        let (cost, capacity) = self.cost_and_capacity?;
        if self.current? > capacity || cost == 0 || cost > capacity {
            return None;
        }
        let mut duration = 100;
        let mut cost_percent = 100;
        let mut capacity_percent = 100;
        let mut suffix = None;
        for block in &item.modifiers {
            if block.kind == Kind::Implicit {
                continue;
            }
            let [stat] = block.stats.as_slice() else {
                return None;
            };
            let value = stat.rolls.first()?.value;
            if value.fract() != 0. {
                return None;
            }
            let roll = value as u32;
            let tier = block.tier?;
            match stat.template.as_str() {
                "#% increased Duration" if tier >= 2 => duration += roll,
                "Recover # Life when Used" | "Recover # Mana when Used" if tier >= 5 => (),
                "#% reduced Charges per use" => cost_percent = 100u32.checked_sub(roll)?,
                "#% increased maximum Charges" => capacity_percent += roll,
                "#% increased Charges gained" => (),
                _ => return None,
            }
            if block.kind == Kind::Suffix {
                suffix = Some(tier);
            }
        }
        // The game truncates duration to tenths of a second and charges to whole units.
        let seconds = f64::from(base.duration? * duration / 100) / 10.;
        if self.seconds? != seconds
            || base.charges_per_use? * cost_percent / 100 != cost
            || base.charges_max? * capacity_percent / 100 != capacity
            || capacity / cost > base.charges_max? / base.charges_per_use?
        {
            return None;
        }
        // A good duration roll is worth keeping with an open or useful suffix.
        if duration > 100 + u32::from(max_duration_percent)
            || suffix.is_some_and(|tier| tier <= 3)
            || duration > 125 && (suffix? < 5 || capacity / cost != 1)
        {
            return None;
        }
        Some(format!(
            "{seconds:.1}s {expected} immunity, {cost} of {capacity} charges per use, no extra use"
        ))
    }
}
