use crate::{Catalogue, Item, Kind, config::Metric};

// Keep even malformed or repeated properties after a blank line for validation.
pub(crate) fn property_line(line: &str) -> bool {
    [
        "Lasts ",
        "Consumes ",
        "Currently has ",
        "Grants Immunity to ",
        "Your speed is unaffected by Slows",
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

pub(crate) struct Verified {
    pub resistance: Option<(Metric, u8)>,
    pub duration_percent: u32,
    pub guard: u32,
    pub uses: u32,
    pub base_uses: u32,
    pub seconds: f64,
    suffix: Option<u8>,
}

fn resistance(line: &str) -> Option<(Metric, u8)> {
    let (amount, element) = line
        .strip_prefix('+')?
        .strip_suffix(" Resistance")?
        .split_once("% to ")?;
    let metric = match element {
        "Fire" => Metric::FireResistance,
        "Cold" => Metric::ColdResistance,
        "Lightning" => Metric::LightningResistance,
        "Chaos" => Metric::ChaosResistance,
        _ => return None,
    };
    let value = amount.parse::<u8>().ok()?;
    (amount.bytes().all(|c| c.is_ascii_digit()) && (1..=100).contains(&value))
        .then_some((metric, value))
}

impl Display {
    pub fn read(&mut self, line: &str) -> Option<()> {
        fn amount(s: &str) -> &str {
            s.strip_suffix(" (augmented)").unwrap_or(s)
        }
        if let Some(s) = line.strip_prefix("Lasts ") {
            let seconds = match s {
                "1 Second" => 1.,
                _ => amount(s.strip_suffix(" Seconds")?).parse::<f64>().ok()?,
            };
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
        } else if line.starts_with("Grants Immunity to ")
            || resistance(line).is_some()
            || matches!(
                line,
                "Your speed is unaffected by Slows" | "15% increased Rarity of Items found"
            )
        {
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
    pub fn verify(&self, item: &Item, by_value: bool) -> Option<Verified> {
        let expected = match item.base.as_deref()? {
            "Staunching Charm" => "Grants Immunity to Bleeding",
            "Thawing Charm" => "Grants Immunity to Freeze",
            "Antidote Charm" => "Grants Immunity to Poison",
            "Dousing Charm" => "Grants Immunity to Ignite",
            "Grounding Charm" => "Grants Immunity to Shock",
            "Stone Charm" => "Grants Immunity to Stun",
            _ if !by_value => return None,
            "Cleansing Charm" => "Grants Immunity to Curses",
            "Silver Charm" => "Your speed is unaffected by Slows",
            "Ruby Charm" => "+25% to Fire Resistance",
            "Topaz Charm" => "+25% to Lightning Resistance",
            "Sapphire Charm" => "+25% to Cold Resistance",
            "Amethyst Charm" => "+18% to Chaos Resistance",
            "Golden Charm" => "15% increased Rarity of Items found",
            _ => return None,
        };
        if self.effect.as_deref()? != expected
            || !(item.rarity == "Magic" || by_value && item.rarity == "Normal")
            || item.quality.is_some_and(|q| !by_value || q == 0)
            || item.sockets.is_some()
        {
            return None;
        }
        let base = &Catalogue::bundled().base(item)?.properties;
        let (cost, capacity) = self.cost_and_capacity?;
        if self.current? > capacity || cost == 0 || cost > capacity {
            return None;
        }
        let mut duration = 100 + u32::from(item.quality.unwrap_or(0));
        let mut cost_percent = 100;
        let mut capacity_percent = 100;
        let mut suffix = None;
        let mut guard = 0;
        for block in &item.modifiers {
            if block.kind == Kind::Implicit {
                continue;
            }
            let [stat] = block.stats.as_slice() else {
                return None;
            };
            let value = stat.rolls.first()?.value;
            if value.fract() != 0. && !(by_value && stat.template == "Gains # Charges per Second") {
                return None;
            }
            let roll = value as u32;
            let tier = block.tier?;
            match stat.template.as_str() {
                "#% increased Duration" if by_value || tier >= 2 => duration += roll,
                "Recover # Life when Used" | "Recover # Mana when Used"
                    if by_value || tier >= 5 => {}
                "Also grants # Guard" if by_value => guard = roll,
                "Gains # Charges per Second"
                | "#% Chance to gain a charge when you kill an enemy"
                    if by_value => {}
                "#% reduced Charges per use" => cost_percent = 100u32.checked_sub(roll)?,
                "#% increased maximum Charges" => capacity_percent += roll,
                "#% increased Charges gained" => (),
                _ => return None,
            }
            if block.kind == Kind::Suffix {
                suffix = Some(tier);
            }
        }
        // Quality charms display the nearest tenth (4s at 7% shows 4.30).
        // Keep truncation for copies without quality and for charge counts.
        let rounding = if item.quality.is_some() { 50 } else { 0 };
        let seconds = f64::from((base.duration? * duration + rounding) / 100) / 10.;
        if self.seconds? != seconds
            || base.charges_per_use? * cost_percent / 100 != cost
            || base.charges_max? * capacity_percent / 100 != capacity
        {
            return None;
        }
        Some(Verified {
            resistance: resistance(expected),
            duration_percent: duration - 100,
            guard,
            seconds,
            uses: capacity / cost,
            base_uses: base.charges_max? / base.charges_per_use?,
            suffix,
        })
    }

    pub fn weak(&self, item: &Item, max_duration_percent: u16) -> Option<String> {
        let check = self.verify(item, false)?;
        // A good duration roll is worth keeping with an open or useful suffix.
        if check.uses > check.base_uses
            || check.duration_percent > u32::from(max_duration_percent)
            || check.suffix.is_some_and(|tier| tier <= 3)
            || check.duration_percent > 25 && (check.suffix? < 5 || check.uses != 1)
        {
            return None;
        }
        let (cost, capacity) = self.cost_and_capacity?;
        let expected = self
            .effect
            .as_deref()?
            .strip_prefix("Grants Immunity to ")?;
        let seconds = check.seconds;
        Some(format!(
            "{seconds:.1}s {expected} immunity, {cost} of {capacity} charges per use, no extra use"
        ))
    }
}
