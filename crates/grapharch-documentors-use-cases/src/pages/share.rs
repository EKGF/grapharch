//! Shares of things that meet a question, and the score they make.
use {grapharch_core::measure::Measure, std::ops::Add};

/// How many of some things meet what is asked of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Count {
    pub(super) met: usize,
    pub(super) of:  usize,
}

impl Add for Count {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self { met: self.met + other.met, of: self.of + other.of }
    }
}

impl Count {
    pub(super) fn measure(self) -> Measure { Measure::of(self.met, self.of) }
}

/// The mean of the shares of several groups in whole percent. A group that
/// asks nothing has no share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Score(Option<u8>);

impl Score {
    pub(super) fn of(groups: impl IntoIterator<Item = Count>) -> Self {
        let (mut sum, mut unit, mut groups_asked) = (0_u128, 1_u128, 0_u128);
        let (mut any, mut all) = (false, true);
        for Count { met, of } in groups {
            if of == 0 {
                continue;
            }
            any |= met > 0;
            all &= met == of;
            let (met, of) = (met as u128, of as u128);
            sum = sum * of + met * unit;
            unit *= of;
            groups_asked += 1;
        }
        if groups_asked == 0 {
            return Self(None);
        }
        let whole = unit * groups_asked;
        let percent = (200 * sum + whole) / (2 * whole);
        // Only what is complete is 100%, and only what has nothing is 0%.
        let percent = match (any, all) {
            (false, _) => 0,
            (_, true) => 100,
            _ => percent.clamp(1, 99),
        };
        Self(u8::try_from(percent).ok())
    }

    pub(super) fn measure(self) -> Option<Measure> {
        self.0.map(Measure::Percent)
    }

    /// The score as text; what asks nothing has none.
    pub(super) fn text(self) -> String {
        self.measure().map_or_else(
            || "Nothing to measure".to_owned(),
            |measure| measure.to_string(),
        )
    }

    /// Where it comes when the lowest is first.
    pub(super) fn rank(self) -> u8 { self.0.unwrap_or(u8::MAX) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(groups: &[(usize, usize)]) -> String {
        Score::of(groups.iter().map(|(met, of)| Count { met: *met, of: *of }))
            .text()
    }

    #[test]
    fn a_score_is_the_mean_of_the_groups_that_ask_something() {
        for (groups, expected) in [
            (&[(27, 37), (1, 3)][..], "53%"),
            // Not 0 of 0, and not 100% either.
            (&[(3, 4), (0, 0)], "75%"),
            (&[(0, 0), (0, 0)], "Nothing to measure"),
            (&[(1, 2), (0, 1)], "25%"),
            // Half a percent is rounded up.
            (&[(1, 200), (0, 0)], "1%"),
            (&[(5, 200)], "3%"),
            (&[(1, 1000)], "1%"),
            (&[(999, 1000), (1, 1)], "99%"),
            (&[(4, 4), (2, 2)], "100%"),
            (&[(0, 4), (0, 2)], "0%"),
        ] {
            assert_eq!(score(groups), expected, "{groups:?}");
        }
    }
}
