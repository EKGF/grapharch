//! How many of a number of things something holds for, in words that a
//! renderer can also draw as a bar.
use std::fmt;

/// Between two parts of a measure.
const BETWEEN: &str = " · ";
/// The label of the things whose place among the others is not known.
pub const NOT_STATED: &str = "Not stated";
/// Parts of one measure; the last counts what is left.
pub const PARTS: usize = 8;

/// Some of the things that a [`Measure`] is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub count: usize,
    /// What these have in common; empty when the text around it says so.
    pub label: String,
}

/// Counts of the things of one group, such as `2 of 6 Deployed · 4 Planned`,
/// or a share in percent. A Markdown code span holds its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Measure {
    Counts {
        total: usize,
        // bounded: PARTS.
        parts: Vec<Part>,
    },
    Percent(u8),
}

impl Measure {
    /// `count` of `total`.
    pub fn of(count: usize, total: usize) -> Self {
        Self::Counts {
            total,
            parts: vec![Part { count, label: String::new() }],
        }
    }

    /// The things of each label, in this order. Those beyond [`PARTS`] are
    /// one part. `None` without any.
    pub fn parts(
        counts: impl IntoIterator<Item = (String, usize)>,
    ) -> Option<Self> {
        let mut parts: Vec<Part> = Vec::new(); // bounded: PARTS.
        let mut total = 0;
        for (label, count) in counts {
            total += count;
            if parts.len() == PARTS {
                let last = &mut parts[PARTS - 1];
                last.count += count;
                "Other states".clone_into(&mut last.label);
                continue;
            }
            // The text between two parts is in none of them.
            let label = label
                .replace(['·', '`', '|'], " ")
                .split_whitespace()
                .collect::<Vec<_>>() // bounded: one label.
                .join(" ");
            parts.push(Part { count, label });
        }
        (total > 0).then_some(Self::Counts { total, parts })
    }

    /// What `text` measures.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if let Some(percent) = text.strip_suffix('%') {
            return percent
                .parse()
                .ok()
                .filter(|percent| *percent <= 100)
                .map(Self::Percent);
        }
        let number = |text: &str| -> Option<(usize, String)> {
            let (number, rest) = text.split_once(' ').unwrap_or((text, ""));
            Some((number.parse().ok()?, rest.trim().to_owned()))
        };
        let (count, rest) = text.split_once(" of ")?;
        let mut others = rest.split(BETWEEN);
        let (total, label) = number(others.next()?)?;
        let mut parts = vec![Part { count: count.parse().ok()?, label }]; // bounded: PARTS.
        for other in others {
            let (count, label) = number(other)?;
            parts.push(Part { count, label });
        }
        let counted = parts
            .iter()
            .try_fold(0_usize, |sum, part| sum.checked_add(part.count))?;
        (parts.len() <= PARTS && counted <= total)
            .then_some(Self::Counts { total, parts })
    }

    /// The width in percent that each part has in a bar.
    pub fn shares(&self) -> Vec<f64> {
        // bounded: PARTS.
        match self {
            Self::Percent(percent) => vec![f64::from(*percent)],
            Self::Counts { total, parts } =>
            {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a width on a screen"
                )]
                parts
                    .iter()
                    .map(|part| {
                        100.0 * part.count as f64 / (*total).max(1) as f64
                    })
                    .collect()
            },
        }
    }
}

impl fmt::Display for Measure {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Percent(percent) => write!(to, "{percent}%"),
            Self::Counts { total, parts } => {
                for (index, Part { count, label }) in parts.iter().enumerate() {
                    if index == 0 {
                        write!(to, "{count} of {total}")?;
                    } else {
                        write!(to, "{BETWEEN}{count}")?;
                    }
                    if !label.is_empty() {
                        write!(to, " {label}")?;
                    }
                }
                Ok(())
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_measure_is_its_own_text() {
        let states = [("In review · late", 2), ("Planned", 1)]
            .map(|(label, count)| (label.to_owned(), count));
        let measure = Measure::parts(states).unwrap();
        assert_eq!(
            measure.to_string(),
            "2 of 3 In review late · 1 Planned"
        );
        for measure in [
            measure,
            Measure::of(0, 0),
            Measure::of(4, 9),
            Measure::Percent(7),
        ] {
            assert_eq!(
                Measure::parse(&measure.to_string()),
                Some(measure)
            );
        }
        for text in ["", "101%", "3 of 2", "none of 4", "1 of 2 · x", "x"] {
            assert_eq!(Measure::parse(text), None, "{text}");
        }
        assert_eq!(Measure::parts([]), None);
    }

    #[test]
    fn many_labels_are_few_parts() {
        let states = (0..20).map(|state| (format!("State {state}"), 1));
        let Some(Measure::Counts { total, parts }) = Measure::parts(states)
        else {
            panic!("counts");
        };
        assert_eq!((total, parts.len()), (20, PARTS));
        assert_eq!(parts[PARTS - 1].count, 13);
    }
}
