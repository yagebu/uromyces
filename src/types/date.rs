use std::fmt::{Debug, Display};

use jiff::civil;
use pyo3::{prelude::*, types::PyDate};
use rkyv::rancor::{Fallible, Source};
use serde::{Deserialize, Serialize};

/// A simple date.
///
/// Dates are stored as [`jiff::civil::Date`].
#[derive(Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Date(civil::Date);

impl Date {
    #[cfg(test)]
    pub const MIN_DATE: Date = Date(civil::Date::MIN);

    /// Construct a date from year, month, and day.
    pub(crate) fn new(year: i16, month: i8, day: i8) -> Result<Self, jiff::Error> {
        civil::Date::new(year, month, day).map(Self)
    }

    /// Try to parse a date from the leading `YYYY-MM-DD` of a string, ignoring any trailing
    /// bytes (e.g. `"2012-12-12.pdf"`).
    pub(crate) fn try_from_str(s: &str) -> Result<Self, DateParseError> {
        s.get(0..10)
            .ok_or(DateParseError::TooShort)?
            .parse::<civil::Date>()
            .map(Self)
            .map_err(DateParseError::Invalid)
    }

    /// Get the year of this date.
    #[must_use]
    pub fn year(self) -> i16 {
        self.0.year()
    }

    /// Get the month of this date.
    #[must_use]
    pub fn month(self) -> i8 {
        self.0.month()
    }

    /// Get the day of this date.
    #[must_use]
    pub fn day(self) -> i8 {
        self.0.day()
    }

    /// Get the day previous to this day.
    #[must_use]
    pub fn previous_day(self) -> Option<Self> {
        self.0.yesterday().ok().map(Self)
    }
}

impl Display for Date {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{:04}-{:02}-{:02}",
            self.year(),
            self.month(),
            self.day()
        )
    }
}

impl Debug for Date {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Date").field(&self.to_string()).finish()
    }
}

/// An error encountered while parsing a [`Date`] from a string.
#[derive(Debug, Clone)]
pub(crate) enum DateParseError {
    /// The string was shorter than `YYYY-MM-DD`.
    TooShort,
    /// The first 10 bytes were not a valid `YYYY-MM-DD` date.
    Invalid(jiff::Error),
}

impl std::error::Error for DateParseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::TooShort => None,
            Self::Invalid(e) => Some(e),
        }
    }
}

impl Display for DateParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooShort => write!(f, "date string is too short, expected format YYYY-MM-DD"),
            Self::Invalid(e) => write!(f, "invalid date: {e}"),
        }
    }
}

impl<'py> IntoPyObject<'py> for &Date {
    type Target = PyDate;
    type Output = Bound<'py, Self::Target>;
    type Error = PyErr;

    fn into_pyobject(self, py: Python<'py>) -> Result<Self::Output, Self::Error> {
        PyDate::new(
            py,
            i32::from(self.year()),
            self.month().cast_unsigned(),
            self.day().cast_unsigned(),
        )
    }
}

impl<'py> FromPyObject<'_, 'py> for Date {
    type Error = PyErr;

    fn extract(obj: Borrowed<'_, 'py, PyAny>) -> Result<Self, Self::Error> {
        let py = obj.py();
        let year = obj.getattr(pyo3::intern!(py, "year"))?.extract()?;
        let month = obj.getattr(pyo3::intern!(py, "month"))?.extract()?;
        let day = obj.getattr(pyo3::intern!(py, "day"))?.extract()?;
        Ok(Self::new(year, month, day).expect("Python date to be a valid date."))
    }
}

// `Date` is archived as a `(year, month, day)` byte tuple, with the year stored little-endian.
impl rkyv::Archive for Date {
    type Archived = [u8; 4];
    type Resolver = ();

    fn resolve(&self, (): Self::Resolver, out: rkyv::Place<Self::Archived>) {
        let [y0, y1] = self.year().to_le_bytes();
        out.write([
            y0,
            y1,
            self.month().cast_unsigned(),
            self.day().cast_unsigned(),
        ]);
    }
}

impl<S: Fallible + ?Sized> rkyv::Serialize<S> for Date {
    fn serialize(&self, _serializer: &mut S) -> Result<Self::Resolver, S::Error> {
        Ok(())
    }
}

impl<D: Fallible + ?Sized> rkyv::Deserialize<Date, D> for [u8; 4]
where
    D::Error: Source,
{
    fn deserialize(&self, _deserializer: &mut D) -> Result<Date, D::Error> {
        let &[y0, y1, month, day] = self;
        Date::new(
            i16::from_le_bytes([y0, y1]),
            month.cast_signed(),
            day.cast_signed(),
        )
        .map_err(Source::new)
    }
}

#[cfg(test)]
mod test {
    use rkyv::rancor::Error as RkyvError;

    use super::*;

    #[test]
    fn date_rkyv_round_trip() {
        let max_date = Date(civil::Date::MAX);
        for date in [
            Date::try_from_str("2023-05-05").unwrap(),
            Date::new(1, 1, 1).unwrap(),
            Date::MIN_DATE,
            max_date,
        ] {
            let bytes = rkyv::to_bytes::<RkyvError>(&date).unwrap();
            let round_tripped = rkyv::from_bytes::<Date, RkyvError>(&bytes).unwrap();
            assert_eq!(round_tripped, date);
        }
    }

    #[test]
    fn date_getters() {
        let date = Date::try_from_str("2023-01-03").unwrap();
        assert_eq!(date.year(), 2023);
        assert_eq!(date.month(), 1);
        assert_eq!(date.day(), 3);
        assert_eq!(date.to_string(), "2023-01-03");
    }

    #[test]
    fn date_from_str() {
        assert!(Date::try_from_str("2022").is_err());
        assert!(Date::try_from_str("2022-12-1").is_err());
        assert!(Date::try_from_str("2022-22-11").is_err());
        let date = Date::try_from_str("2022-12-12").unwrap();
        assert_eq!((date.year(), date.month(), date.day()), (2022, 12, 12));
        let date = Date::try_from_str("2022-12-12aasdfasdfasdf").unwrap();
        assert_eq!((date.year(), date.month(), date.day()), (2022, 12, 12));
    }

    #[test]
    fn date_from_str_invalid_parse() {
        assert!(Date::try_from_str("abcd-12-12").is_err());
        assert!(Date::try_from_str("2022-ab-12").is_err());
        assert!(Date::try_from_str("2022-12-ab").is_err());
        assert!(Date::try_from_str("2022-02-30").is_err());
    }

    #[test]
    fn date_serialisation() {
        let date = serde_json::from_str::<Date>("\"2022-12-12\"").unwrap();
        assert_eq!(serde_json::to_string(&date).unwrap(), "\"2022-12-12\"");
        assert!(serde_json::from_str::<Date>("\"2022\"").is_err());
        assert!(serde_json::from_str::<Date>("\"2022-12-111\"").is_err());
    }

    #[test]
    fn date_from_ymd() {
        let date = Date::new(2023, 6, 15).unwrap();
        assert_eq!(date.year(), 2023);
        assert_eq!(date.month(), 6);
        assert_eq!(date.day(), 15);

        assert!(Date::new(2023, 2, 30).is_err());
    }

    #[test]
    fn date_previous_day() {
        let date = Date::new(2023, 6, 15).unwrap();
        let prev = date.previous_day().unwrap();
        assert_eq!(prev.to_string(), "2023-06-14");

        let date = Date::new(2023, 3, 1).unwrap();
        let prev = date.previous_day().unwrap();
        assert_eq!(prev.to_string(), "2023-02-28");

        let date = Date::new(2023, 1, 1).unwrap();
        let prev = date.previous_day().unwrap();
        assert_eq!(prev.to_string(), "2022-12-31");

        // MIN_DATE has no previous day
        assert!(Date::MIN_DATE.previous_day().is_none());
    }

    #[test]
    fn date_debug() {
        let date = Date::new(2023, 6, 15).unwrap();
        assert_eq!(format!("{date:?}"), "Date(\"2023-06-15\")");
    }

    #[test]
    fn date_ordering() {
        let d1 = Date::new(2023, 1, 1).unwrap();
        let d2 = Date::new(2023, 1, 2).unwrap();
        let d3 = Date::new(2023, 2, 1).unwrap();

        assert!(d1 < d2);
        assert!(d2 < d3);
        assert!(Date::MIN_DATE < d1);

        // Equality
        let d1_copy = Date::new(2023, 1, 1).unwrap();
        assert_eq!(d1, d1_copy);
    }

    #[test]
    fn date_display_padding() {
        let date = Date::new(2023, 1, 5).unwrap();
        assert_eq!(date.to_string(), "2023-01-05");
        let date = Date::new(123, 12, 31).unwrap();
        assert_eq!(date.to_string(), "0123-12-31");
    }
}
