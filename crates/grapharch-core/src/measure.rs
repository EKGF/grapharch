//! How many of a number of things something holds for, which a renderer can
//! draw as a bar, and the values by which readers can choose a row.
//!
//! Documentors write both as a semantic Markdown link, so that no renderer
//! has to read them from words: `[2 of 6 deployed](urn:grapharch:measure:…)`
//! has the words for those that draw nothing, and a link to values has none.
use {
    percent_encoding::{
        AsciiSet,
        NON_ALPHANUMERIC,
        percent_decode_str,
        utf8_percent_encode,
    },
    std::fmt,
};

/// Semantic Markdown link prefix of a measure.
const MEASURE: &str = "urn:grapharch:measure:";
/// Semantic Markdown link prefix of the values of a cell.
const VALUES: &str = "urn:grapharch:values:";
/// What a label has that is not itself in a destination.
const ESCAPED: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.');
/// The label of the things whose place among the others is not known.
pub const NOT_STATED: &str = "Not stated";
/// Parts of one measure, one of which may count the labels that are left.
pub const PARTS: usize = 8;

fn encode(text: &str) -> String {
    utf8_percent_encode(text, ESCAPED).to_string()
}

fn decode(text: &str) -> Option<String> {
    Some(percent_decode_str(text).decode_utf8().ok()?.into_owned())
}

/// Whether a link destination is a measure or values, and leads nowhere.
pub fn semantic(destination: &str) -> bool {
    destination.starts_with(MEASURE) || destination.starts_with(VALUES)
}

/// Some of the things that a [`Measure`] is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub count: usize,
    /// What these have in common; empty when the text around it says so.
    pub label: String,
}

/// Counts of the things of one group, such as `2 of 6 deployed · 4 Planned`,
/// or a share in percent.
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

    /// The things of each label, in this order, and those that are
    /// `unstated`. When there are more than [`PARTS`], one part counts the
    /// last labels. `None` without any.
    pub fn parts(
        counts: impl IntoIterator<Item = (String, usize)>,
        unstated: usize,
    ) -> Option<Self> {
        let most = PARTS - usize::from(unstated > 0);
        let mut parts: Vec<Part> = Vec::new(); // bounded: PARTS.
        let mut total = unstated;
        for (label, count) in counts {
            total += count;
            if parts.len() == most {
                let last = &mut parts[most - 1];
                last.count += count;
                "Other states".clone_into(&mut last.label);
            } else {
                parts.push(Part { count, label });
            }
        }
        if unstated > 0 {
            let label = NOT_STATED.to_owned();
            parts.push(Part { count: unstated, label });
        }
        (total > 0).then_some(Self::Counts { total, parts })
    }

    /// The link destination that says this.
    pub fn destination(&self) -> String {
        match self {
            Self::Percent(percent) => format!("{MEASURE}{percent}"),
            Self::Counts { total, parts } => {
                parts.iter().fold(
                    format!("{MEASURE}{total}"),
                    |text, Part { count, label }| {
                        format!("{text};{count}={}", encode(label))
                    },
                )
            },
        }
    }

    /// What a link destination measures.
    pub fn from_destination(destination: &str) -> Option<Self> {
        let mut fields = destination.strip_prefix(MEASURE)?.split(';');
        let total = fields.next()?;
        // bounded: PARTS.
        let mut parts: Vec<Part> = Vec::new();
        for field in fields {
            let (count, label) = field.split_once('=')?;
            if parts.len() == PARTS {
                return None;
            }
            parts.push(Part {
                count: count.parse().ok()?,
                label: decode(label)?,
            });
        }
        if parts.is_empty() {
            return total
                .parse()
                .ok()
                .filter(|percent| *percent <= 100)
                .map(Self::Percent);
        }
        let total = total.parse().ok()?;
        let counted = parts
            .iter()
            .try_fold(0_usize, |sum, part| sum.checked_add(part.count))?;
        (counted <= total).then_some(Self::Counts { total, parts })
    }

    /// The words of each part.
    pub fn words(&self) -> Vec<String> {
        // bounded: PARTS.
        match self {
            Self::Percent(percent) => vec![format!("{percent}%")],
            Self::Counts { total, parts } => {
                parts
                    .iter()
                    .enumerate()
                    .map(|(index, Part { count, label })| {
                        let of = if index == 0 {
                            format!("{count} of {total}")
                        } else {
                            count.to_string()
                        };
                        if label.is_empty() {
                            of
                        } else {
                            format!("{of} {label}")
                        }
                    })
                    .collect()
            },
        }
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
        to.write_str(&self.words().join(" · "))
    }
}

/// The values of one cell of a list, all of them also when the cell names
/// only some.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Values {
    // bounded: the facts of one row.
    pub values: Vec<String>,
    /// What the list says of a row that has no value, or lacks one.
    pub none:   Option<String>,
}

impl Values {
    /// The link destination that says this.
    pub fn destination(&self) -> String {
        let values = self.values.iter().map(|value| encode(value));
        let none = self.none.iter().map(|none| format!("!{}", encode(none)));
        let all: Vec<String> = values.chain(none).collect(); // bounded: `values`.
        format!("{VALUES}{}", all.join(";"))
    }

    /// The values that a link destination has.
    pub fn from_destination(destination: &str) -> Option<Self> {
        let mut found = Self::default();
        for field in destination.strip_prefix(VALUES)?.split(';') {
            match field.strip_prefix('!') {
                Some(none) => found.none = Some(decode(none)?),
                None if field.is_empty() => {},
                None => found.values.push(decode(field)?),
            }
        }
        Some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_measure_is_read_from_its_destination() {
        let states = [("In review · late (2; 3=x)", 2), ("Ready 100%", 1)]
            .map(|(label, count)| (label.to_owned(), count));
        let measure = Measure::parts(states, 0).unwrap();
        assert_eq!(
            measure.to_string(),
            "2 of 3 In review · late (2; 3=x) · 1 Ready 100%"
        );
        for measure in [
            measure,
            Measure::of(0, 0),
            Measure::of(4, 9),
            Measure::Percent(7),
        ] {
            let destination = measure.destination();
            assert!(semantic(&destination));
            assert_eq!(
                Measure::from_destination(&destination),
                Some(measure)
            );
        }
        for text in ["", "101", "2;3=", "x;1=", "3;1", "3;1=%FF"] {
            let destination = format!("{MEASURE}{text}");
            assert_eq!(
                Measure::from_destination(&destination),
                None,
                "{text}"
            );
        }
        assert_eq!(Measure::parts([], 0), None);
    }

    #[test]
    fn values_are_read_from_their_destination() {
        for values in [Values::default(), Values {
            values: vec!["Notary; !1".to_owned(), "漁港".to_owned()],
            none:   Some(NOT_STATED.to_owned()),
        }] {
            assert_eq!(
                Values::from_destination(&values.destination()),
                Some(values)
            );
        }
        assert_eq!(Values::from_destination("https://ekgf.org"), None);
    }

    #[test]
    fn many_labels_are_few_parts() {
        let states = |count: usize| {
            (0..count).map(|state| (format!("State {state}"), 1))
        };
        for (count, unstated, other) in
            [(20, 0, Some(13)), (20, 2, Some(14)), (8, 0, None)]
        {
            let Some(Measure::Counts { total, parts }) =
                Measure::parts(states(count), unstated)
            else {
                panic!("counts");
            };
            assert_eq!((total, parts.len()), (count + unstated, PARTS));
            let of = |label: &str| {
                parts
                    .iter()
                    .find(|part| part.label == label)
                    .map(|part| part.count)
            };
            assert_eq!(of("Other states"), other);
            // What is not stated is no state.
            assert_eq!(of(NOT_STATED), (unstated > 0).then_some(unstated));
        }
    }
}
