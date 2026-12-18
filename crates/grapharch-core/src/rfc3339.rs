//! RFC 3339 instants in the one lexical form GraphArch reads and writes.
//!
//! The written form is `YYYY-MM-DDThh:mm:ss[.fff[fff[fff]]]±hh:mm`: the
//! offset is always numeric (`+00:00` for UTC, never `Z`), and a nonzero
//! fraction takes three, six or nine digits, whichever is the shortest exact
//! one. These strings are `xsd:dateTime` literals in the knowledge graph and
//! `datetime` attributes in rendered pages, so the form is part of the
//! output.
use {
    anyhow::{Result, anyhow},
    jiff::{
        Timestamp,
        ZonedDateTime,
        civil::DateTime,
        tz::{Offset, TimeZone},
    },
};

/// An instant with an RFC 3339 lexical form.
pub trait Rfc3339: Sized {
    /// Read `YYYY-MM-DDThh:mm:ss[.f…](Z|±hh:mm)`; anything else is an error.
    fn parse_rfc3339(value: &str) -> Result<Self>;

    /// The lexical form, with a numeric offset.
    fn to_rfc3339(&self) -> String;
}

/// An instant that keeps the offset it was written with.
impl Rfc3339 for ZonedDateTime {
    fn parse_rfc3339(value: &str) -> Result<Self> {
        zoned(value).ok_or_else(|| {
            anyhow!("{value:?} is not an RFC 3339 date and time")
        })
    }

    fn to_rfc3339(&self) -> String {
        let fraction = match self.subsec_nanosecond() {
            0 => "",
            nanos if nanos % 1_000_000 == 0 => "%.3f",
            nanos if nanos % 1_000 == 0 => "%.6f",
            _ => "%.9f",
        };
        self.strftime(&format!("%Y-%m-%dT%H:%M:%S{fraction}%:z"))
            .to_string()
    }
}

/// An instant in UTC; a written offset is applied and then dropped.
impl Rfc3339 for Timestamp {
    fn parse_rfc3339(value: &str) -> Result<Self> {
        Ok(ZonedDateTime::parse_rfc3339(value)?.timestamp())
    }

    fn to_rfc3339(&self) -> String {
        self.to_zoned_datetime(TimeZone::UTC).to_rfc3339()
    }
}

/// The instant `value` denotes, in a fixed zone at its written offset.
fn zoned(value: &str) -> Option<ZonedDateTime> {
    let (civil, rest) = value
        .is_ascii()
        .then(|| value.split_at_checked(19))
        .flatten()?;
    let [year, month, day, hour, minute, second] =
        [0..4, 5..7, 8..10, 11..13, 14..16, 17..19]
            .map(|field| number(&civil[field]));
    let separators = civil.as_bytes();
    let (fraction, zone) = match rest.strip_prefix('.') {
        Some(rest) => {
            rest.split_at(
                rest.find(|c: char| !c.is_ascii_digit())
                    .filter(|&digits| digits > 0)?,
            )
        },
        None => ("", rest),
    };
    // Digits beyond the ninth are below the resolution and are dropped.
    let nanosecond = format!("{:0<9.9}", fraction).parse().ok()?;
    let offset = match zone.as_bytes() {
        b"Z" | b"z" => Offset::UTC,
        [sign @ (b'+' | b'-'), _, _, b':', _, _] => {
            let (hours, minutes) = (number(&zone[1..3])?, number(&zone[4..6])?);
            let seconds = (hours < 24 && minutes < 60)
                .then_some(i32::from(hours) * 3600 + i32::from(minutes) * 60)?;
            Offset::from_seconds(if *sign == b'-' { -seconds } else { seconds })
                .ok()?
        },
        _ => return None,
    };
    (separators[4] == b'-' &&
        separators[7] == b'-' &&
        matches!(separators[10], b'T' | b't' | b' ') &&
        separators[13] == b':' &&
        separators[16] == b':')
        .then_some(())?;
    let civil = DateTime::new(
        year?,
        i8::try_from(month?).ok()?,
        i8::try_from(day?).ok()?,
        i8::try_from(hour?).ok()?,
        i8::try_from(minute?).ok()?,
        i8::try_from(second?).ok()?,
        nanosecond,
    )
    .ok()?;
    Some(
        offset
            .to_timestamp(civil)
            .ok()?
            .to_zoned_datetime(TimeZone::fixed(offset)),
    )
}

/// An unsigned decimal field of digits only.
fn number(digits: &str) -> Option<i16> {
    digits
        .bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| digits.parse().ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use {
        super::Rfc3339,
        jiff::{Timestamp, ZonedDateTime},
    };

    #[test]
    fn utc_instants_are_written_with_a_numeric_offset() -> anyhow::Result<()> {
        for (nanosecond, lexical) in [
            (0, "2020-04-08T00:00:01+00:00"),
            (500_000_000, "2020-04-08T00:00:01.500+00:00"),
            (120_000, "2020-04-08T00:00:01.000120+00:00"),
            (7, "2020-04-08T00:00:01.000000007+00:00"),
        ] {
            let instant = Timestamp::new(1_586_304_001, nanosecond)?;
            assert_eq!(instant.to_rfc3339(), lexical);
            assert_eq!(Timestamp::parse_rfc3339(lexical)?, instant);
        }
        assert_eq!(
            Timestamp::from_second(-1)?.to_rfc3339(),
            "1969-12-31T23:59:59+00:00"
        );
        Ok(())
    }

    #[test]
    fn a_written_offset_is_kept() -> anyhow::Result<()> {
        for (written, lexical) in [
            (
                "2020-06-20T12:36:22.5+02:00",
                "2020-06-20T12:36:22.500+02:00",
            ),
            (
                "2020-06-20T23:30:00-05:30",
                "2020-06-20T23:30:00-05:30",
            ),
            (
                "2020-06-20T12:36:22Z",
                "2020-06-20T12:36:22+00:00",
            ),
            (
                "2020-06-20t12:36:22z",
                "2020-06-20T12:36:22+00:00",
            ),
            (
                "2020-06-20 12:36:22-00:00",
                "2020-06-20T12:36:22+00:00",
            ),
            (
                "2020-06-20T12:36:22.1234567891+00:00",
                "2020-06-20T12:36:22.123456789+00:00",
            ),
        ] {
            assert_eq!(
                ZonedDateTime::parse_rfc3339(written)?.to_rfc3339(),
                lexical
            );
        }
        let local = ZonedDateTime::parse_rfc3339("2020-06-20T23:30:00-05:30")?;
        assert_eq!(local.date().to_string(), "2020-06-20");
        assert_eq!(
            Timestamp::parse_rfc3339("2020-06-20T23:30:00-05:30")?.to_rfc3339(),
            "2020-06-21T05:00:00+00:00"
        );
        Ok(())
    }

    #[test]
    fn other_lexical_forms_fail() {
        for value in [
            "",
            "2020-06-20",
            "2020-06-20T12:36:22",
            "2020-06-20T12:36Z",
            "2020-06-20T12:36:22.Z",
            "2020-06-20T12:36:22+0200",
            "2020-06-20T12:36:22+02",
            "2020-06-20T12:36:22+24:00",
            "2020-06-20T12:36:22+02:60",
            "2020-06-20T24:00:00Z",
            "2020-02-30T12:36:22Z",
            "2020-6-20T12:36:22Z",
            "+020-06-20T12:36:22Z",
            "2020-06-20T12:36:22Z ",
            "2020-06-20T12:36:22Z[UTC]",
            "2020-06-20T12:36:22é",
        ] {
            assert!(
                ZonedDateTime::parse_rfc3339(value).is_err(),
                "{value:?} must fail"
            );
        }
    }
}
