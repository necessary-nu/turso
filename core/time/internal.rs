use std::fmt::Write as _;
use std::ops::{Deref, Sub};

use jiff::civil::{self, DateTime, Weekday};
use jiff::tz::Offset;
use jiff::{SignedDuration, Span, Timestamp};

use turso_ext::Value;

use crate::time::{Result, TimeError};

const DAYS_BEFORE_EPOCH: i64 = 719162;
const TIME_BLOB_SIZE: usize = 13;
const VERSION: u8 = 1;
const NANOS_PER_SECOND: i32 = 1_000_000_000;

const UNIX_EPOCH: DateTime = DateTime::constant(1970, 1, 1, 0, 0, 0, 0);
/// The seconds since the Unix epoch of `DateTime::MIN`, -9999-01-01T00:00:00.
const MIN_SECONDS: i64 = -377_705_116_800;
/// The seconds since the Unix epoch of the last second of `DateTime::MAX`,
/// 9999-12-31T23:59:59.
const MAX_SECONDS: i64 = 253_402_300_799;

/// A point in time in UTC, kept as the seconds and nanoseconds since the Unix
/// epoch that a time BLOB holds. Its range is the range of `DateTime`, from
/// year -9999 to year 9999. The functions that need the calendar convert it to
/// a `DateTime`.
#[derive(Debug, PartialEq, PartialOrd, Eq, Clone, Copy)]
pub struct Time {
    /// The whole seconds since the Unix epoch, rounded down.
    seconds: i64,
    /// The nanoseconds after `seconds`, from 0 to 999_999_999.
    nanoseconds: i32,
}

#[derive(Debug, PartialEq, Eq, PartialOrd)]
pub struct Duration {
    inner: SignedDuration,
}

#[derive(strum_macros::Display, strum_macros::EnumString)]
pub enum TimeField {
    #[strum(to_string = "millennium")]
    Millennium,
    #[strum(to_string = "century")]
    Century,
    #[strum(to_string = "decade")]
    Decade,
    #[strum(to_string = "year")]
    Year,
    #[strum(to_string = "quarter")]
    Quarter,
    #[strum(to_string = "month")]
    Month,
    #[strum(to_string = "day")]
    Day,
    #[strum(to_string = "hour")]
    Hour,
    #[strum(to_string = "minute")]
    Minute,
    #[strum(to_string = "second")]
    Second,
    #[strum(to_string = "millisecond")]
    MilliSecond,
    #[strum(to_string = "milli")]
    Milli,
    #[strum(to_string = "microsecond")]
    MicroSecond,
    #[strum(to_string = "micro")]
    Micro,
    #[strum(to_string = "nanosecond")]
    NanoSecond,
    #[strum(to_string = "nano")]
    Nano,
    #[strum(to_string = "isoyear")]
    IsoYear,
    #[strum(to_string = "isoweek")]
    IsoWeek,
    #[strum(to_string = "isodow")]
    IsoDow,
    #[strum(to_string = "yearday")]
    YearDay,
    #[strum(to_string = "weekday")]
    WeekDay,
    #[strum(to_string = "epoch")]
    Epoch,
}

#[derive(strum_macros::Display, strum_macros::EnumString)]
pub(super) enum TimeRoundField {
    #[strum(to_string = "millennium")]
    Millennium,
    #[strum(to_string = "century")]
    Century,
    #[strum(to_string = "decade")]
    Decade,
    #[strum(to_string = "year")]
    Year,
    #[strum(to_string = "quarter")]
    Quarter,
    #[strum(to_string = "month")]
    Month,
    #[strum(to_string = "week")]
    Week,
    #[strum(to_string = "day")]
    Day,
    #[strum(to_string = "hour")]
    Hour,
    #[strum(to_string = "minute")]
    Minute,
    #[strum(to_string = "second")]
    Second,
    #[strum(to_string = "millisecond")]
    MilliSecond,
    #[strum(to_string = "milli")]
    Milli,
    #[strum(to_string = "microsecond")]
    MicroSecond,
    #[strum(to_string = "micro")]
    Micro,
}

impl Default for Time {
    fn default() -> Self {
        Self::new()
    }
}

impl TryFrom<Vec<u8>> for Time {
    type Error = TimeError;

    fn try_from(value: Vec<u8>) -> Result<Time> {
        if value.len() != TIME_BLOB_SIZE {
            return Err(TimeError::InvalidSize);
        }
        if value[0] != VERSION {
            return Err(TimeError::MismatchVersion);
        }

        let seconds = value[8] as i64
            | (value[7] as i64) << 8
            | (value[6] as i64) << 16
            | (value[5] as i64) << 24
            | (value[4] as i64) << 32
            | (value[3] as i64) << 40
            | (value[2] as i64) << 48
            | (value[1] as i64) << 56;

        let nanoseconds = value[12] as u32
            | (value[11] as u32) << 8
            | (value[10] as u32) << 16
            | (value[9] as u32) << 24;

        let seconds = seconds
            .checked_sub(3600 * 24 * DAYS_BEFORE_EPOCH)
            .ok_or(TimeError::InvalidFormat)?;

        Time::from_unix(seconds, nanoseconds).ok_or(TimeError::InvalidFormat)
    }
}

impl Time {
    /// Returns the current time.
    pub fn new() -> Self {
        Self::after_epoch(Timestamp::now().as_duration())
            .expect("the range of Timestamp is in the range of DateTime")
    }

    /// The time `seconds` and `nanoseconds` after the Unix epoch, or None if
    /// `nanoseconds` is a second or more or the time is out of range.
    pub(super) fn from_unix(seconds: i64, nanoseconds: u32) -> Option<Self> {
        let nanoseconds = i32::try_from(nanoseconds)
            .ok()
            .filter(|&nanoseconds| nanoseconds < NANOS_PER_SECOND)?;
        Self::in_range(seconds, nanoseconds)
    }

    pub(super) fn from_unix_milli(milliseconds: i64) -> Option<Self> {
        Self::from_unix_units(milliseconds, 1_000_000)
    }

    pub(super) fn from_unix_micro(microseconds: i64) -> Option<Self> {
        Self::from_unix_units(microseconds, 1_000)
    }

    /// Every i64 number of nanoseconds is in range: it spans about 292 years
    /// on each side of the Unix epoch.
    pub(super) fn from_unix_nano(nanoseconds: i64) -> Self {
        Self::from_unix_units(nanoseconds, 1)
            .expect("i64 nanoseconds from the Unix epoch are in the range of DateTime")
    }

    /// The time `count` units of `unit_nanos` after the Unix epoch, or None if
    /// it is out of range. `unit_nanos` must divide a second.
    fn from_unix_units(count: i64, unit_nanos: i32) -> Option<Self> {
        let per_second = i64::from(NANOS_PER_SECOND / unit_nanos);
        let units = i32::try_from(count.rem_euclid(per_second))
            .expect("the remainder is less than a second of units");
        Self::in_range(count.div_euclid(per_second), units * unit_nanos)
    }

    pub(super) fn into_blob(self) -> Value {
        let seconds = self.seconds + (3600 * 24 * DAYS_BEFORE_EPOCH);
        let nanoseconds = self.nanoseconds as u32;

        let mut blob = [0u8; TIME_BLOB_SIZE];
        blob[0] = VERSION;
        blob[1] = (seconds >> 56) as u8; // bytes 1-8: seconds
        blob[2] = (seconds >> 48) as u8;
        blob[3] = (seconds >> 40) as u8;
        blob[4] = (seconds >> 32) as u8;
        blob[5] = (seconds >> 24) as u8;
        blob[6] = (seconds >> 16) as u8;
        blob[7] = (seconds >> 8) as u8;
        blob[8] = seconds as u8;
        blob[9] = (nanoseconds >> 24) as u8; // bytes 9-12: nanoseconds
        blob[10] = (nanoseconds >> 16) as u8;
        blob[11] = (nanoseconds >> 8) as u8;
        blob[12] = (nanoseconds) as u8;

        Value::from_blob(blob.to_vec())
    }

    /// Reads RFC 3339 text, `YYYY-MM-DD HH:MM:SS`, `YYYY-MM-DD` or
    /// `HH:MM:SS`. A time without a date is on 0001-01-01. Second 60, a leap
    /// second, is an error, as in the SQLite date and time functions.
    pub(super) fn parse(text: &str) -> Option<Self> {
        if let Some(utc) = parse_rfc3339(text) {
            return Some(Self::from_datetime(utc));
        }
        if let Ok(dt) = DateTime::strptime("%Y-%m-%d %H:%M:%S", text) {
            return (!is_second_60(text)).then(|| Self::from_datetime(dt));
        }
        if let Ok(date) = civil::Date::strptime("%Y-%m-%d", text) {
            return Some(Self::from_datetime(
                date.to_datetime(civil::Time::midnight()),
            ));
        }
        let time = civil::Time::strptime("%H:%M:%S", text).ok()?;
        if is_second_60(text) {
            return None;
        }
        Some(Self::from_datetime(civil::date(1, 1, 1).to_datetime(time)))
    }

    pub(super) fn fmt_iso(&self, offset_sec: i32) -> Result<String> {
        let local = self.local(offset_sec)?;
        let mut out = String::new();
        push_date(&mut out, local);
        out.push('T');
        push_clock(&mut out, local);
        if local.subsec_nanosecond() != 0 {
            write!(out, ".{:09}", local.subsec_nanosecond()).unwrap();
        }
        if offset_sec == 0 {
            out.push('Z');
        } else {
            // RFC 3339 has no seconds in an offset, so round it to the minute.
            let sign = if offset_sec < 0 { '-' } else { '+' };
            let minutes = (offset_sec.unsigned_abs() + 30) / 60;
            write!(out, "{sign}{:02}:{:02}", minutes / 60, minutes % 60).unwrap();
        }
        Ok(out)
    }

    pub(super) fn fmt_datetime(&self, offset_sec: i32) -> Result<String> {
        let local = self.local(offset_sec)?;
        let mut out = String::new();
        push_date(&mut out, local);
        out.push(' ');
        push_clock(&mut out, local);
        Ok(out)
    }

    pub(super) fn fmt_date(&self, offset_sec: i32) -> Result<String> {
        let local = self.local(offset_sec)?;
        let mut out = String::new();
        push_date(&mut out, local);
        Ok(out)
    }

    pub(super) fn fmt_time(&self, offset_sec: i32) -> Result<String> {
        let local = self.local(offset_sec)?;
        let mut out = String::new();
        push_clock(&mut out, local);
        Ok(out)
    }

    /// The civil date and time at `offset_sec` seconds east of UTC.
    fn local(&self, offset_sec: i32) -> Result<DateTime> {
        if offset_sec.unsigned_abs() >= 86_400 {
            return Err(TimeError::InvalidFormat);
        }
        let local = self
            .plus(SignedDuration::from_secs(offset_sec.into()))
            .ok_or(TimeError::InvalidFormat)?;
        Ok(local.datetime())
    }

    pub(super) fn trunc_field(&self, field: TimeRoundField) -> Result<Option<Self>> {
        use TimeRoundField::*;

        let dt = self.datetime();
        let full_year = i32::from(dt.year());
        let year: i32;
        let mut month: i32 = 1;
        let mut week: i32 = 0;
        let mut day: i64 = 1;
        let mut hour: i64 = 0;
        let mut minutes: i64 = 0;
        let mut seconds: i64 = 0;
        let mut nano_secs: i64 = 0;

        match field {
            Millennium => {
                let millennium = (full_year / 1000) * 1000;
                year = millennium;
            }
            Century => {
                let century = (full_year / 100) * 100;
                year = century;
            }
            Decade => {
                let decade = (full_year / 10) * 10;
                year = decade;
            }
            Year => {
                year = full_year;
            }
            Quarter => {
                let quarter = (i32::from(dt.month()) - 1) / 3;
                year = full_year;
                month = (quarter * 3) + 1;
            }
            Month => {
                year = full_year;
                month = dt.month().into();
            }
            Week => {
                let isoweek = dt.iso_week_date();
                year = isoweek.year().into();
                week = isoweek.week().into();
            }
            Day => {
                year = full_year;
                month = dt.month().into();
                day = dt.day().into();
            }
            Hour => {
                year = full_year;
                month = dt.month().into();
                day = dt.day().into();
                hour = dt.hour().into();
            }
            Minute => {
                year = full_year;
                month = dt.month().into();
                day = dt.day().into();
                hour = dt.hour().into();
                minutes = dt.minute().into();
            }
            Second => {
                year = full_year;
                month = dt.month().into();
                day = dt.day().into();
                hour = dt.hour().into();
                minutes = dt.minute().into();
                seconds = dt.second().into();
            }
            MilliSecond | Milli => {
                year = full_year;
                month = dt.month().into();
                day = dt.day().into();
                hour = dt.hour().into();
                minutes = dt.minute().into();
                seconds = dt.second().into();
                nano_secs = (dt.subsec_nanosecond() / 1_000_000 * 1_000_000).into();
            }
            MicroSecond | Micro => {
                year = full_year;
                month = dt.month().into();
                day = dt.day().into();
                hour = dt.hour().into();
                minutes = dt.minute().into();
                seconds = dt.second().into();
                nano_secs = (dt.subsec_nanosecond() / 1_000 * 1_000).into();
            }
        };

        let ret = Self::time_date(year, month, day, hour, minutes, seconds, nano_secs)?;

        let mut ret = match ret {
            Some(t) => t,
            None => return Ok(None),
        };

        if week != 0 {
            ret = ret.time_add_date(0, 0, ((week - 1) * 7) as i64)?;
        }

        Ok(Some(ret))
    }

    /// The time at the given date and time in UTC, or None if it is out of
    /// range. The fields are added to 0001-01-01 00:00:00, so a field outside
    /// its usual range carries into the larger fields: October 32 is
    /// November 1. A year or month of 0 is the same as 1.
    pub(super) fn time_date(
        year: i32,
        month: i32,
        day: i64,
        hour: i64,
        minutes: i64,
        seconds: i64,
        nano_secs: i64,
    ) -> Result<Option<Self>> {
        let years = if year == 0 { 0 } else { i64::from(year) - 1 };
        let months = if month == 0 { 0 } else { i64::from(month) - 1 };
        let start = civil::date(1, 1, 1).to_datetime(civil::Time::midnight());
        // The day is 1, so adding months never moves it.
        let Some(first_day) = add_months(start, years * 12 + months) else {
            return Ok(None);
        };
        // The sum cannot overflow i128: each term is less than 2^63 * 2^47.
        let second = i128::from(NANOS_PER_SECOND);
        let nanos = (i128::from(day) - 1) * 86_400 * second
            + i128::from(hour) * 3_600 * second
            + i128::from(minutes) * 60 * second
            + i128::from(seconds) * second
            + i128::from(nano_secs);
        let Some(duration) = SignedDuration::try_from_nanos_i128(nanos) else {
            return Ok(None);
        };
        Ok(Self::from_datetime(first_day).plus(duration))
    }

    pub(super) fn time_add_date(self, years: i32, months: i32, days: i64) -> Result<Self> {
        let mut dt = self.datetime();
        // The years and the months are separate steps. Each step can move
        // the day back to the last day of a shorter month.
        if years != 0 {
            dt = add_months(dt, i64::from(years) * 12).ok_or(TimeError::CreationError)?;
        }
        if months != 0 {
            dt = add_months(dt, months.into()).ok_or(TimeError::CreationError)?;
        }
        let seconds = days.checked_mul(86_400).ok_or(TimeError::CreationError)?;
        Self::from_datetime(dt)
            .plus(SignedDuration::from_secs(seconds))
            .ok_or(TimeError::CreationError)
    }

    pub(super) fn add_duration(&self, d: Duration) -> Option<Self> {
        self.plus(d.inner)
    }

    fn plus(&self, duration: SignedDuration) -> Option<Self> {
        Self::after_epoch(self.since_epoch().checked_add(duration)?)
    }

    pub(super) fn get_second(&self) -> i64 {
        // UTC has no leap seconds, so each minute is 60 seconds.
        self.seconds.rem_euclid(60)
    }

    pub(super) fn get_nanosecond(&self) -> i64 {
        self.nanoseconds.into()
    }

    /// The time rounded down to a multiple of `d` since the Unix epoch.
    pub(super) fn trunc_duration(&self, d: Duration) -> Result<Self> {
        let (stamp, span) = self.rounding_parts(&d)?;
        let delta_down = stamp % span;
        let shift = match delta_down.cmp(&0) {
            std::cmp::Ordering::Equal => 0,
            std::cmp::Ordering::Greater => -delta_down,
            std::cmp::Ordering::Less => -(span - delta_down.abs()),
        };
        self.shifted(shift)
    }

    /// The time rounded to the nearest multiple of `d` since the Unix epoch.
    /// A time halfway between two multiples rounds up.
    pub(super) fn round_duration(&self, d: Duration) -> Result<Self> {
        let (stamp, span) = self.rounding_parts(&d)?;
        let delta_down = stamp % span;
        if delta_down == 0 {
            return self.shifted(0);
        }
        let (delta_up, delta_down) = if delta_down < 0 {
            (delta_down.abs(), span - delta_down.abs())
        } else {
            (span - delta_down, delta_down)
        };
        if delta_up <= delta_down {
            self.shifted(delta_up)
        } else {
            self.shifted(-delta_down)
        }
    }

    /// The nanoseconds since the Unix epoch and the nanoseconds of `d`, for
    /// rounding. Both must fit in i64, and `d` must be positive.
    fn rounding_parts(&self, d: &Duration) -> Result<(i64, i64)> {
        let span = i64::try_from(d.inner.as_nanos()).map_err(|_| TimeError::RoundingError)?;
        if span <= 0 {
            return Err(TimeError::RoundingError);
        }
        let stamp = self.to_unix_nano().ok_or(TimeError::RoundingError)?;
        Ok((stamp, span))
    }

    fn shifted(&self, nanoseconds: i64) -> Result<Self> {
        self.plus(SignedDuration::from_nanos(nanoseconds))
            .ok_or(TimeError::RoundingError)
    }

    pub(super) fn time_get(&self, field: TimeField) -> Value {
        use TimeField::*;

        let dt = self.datetime();
        let year = i64::from(dt.year());
        let nanosecond = i64::from(self.nanoseconds);
        match field {
            Millennium => Value::from_integer(year / 1000),
            Century => Value::from_integer(year / 100),
            Decade => Value::from_integer(year / 10),
            Year => Value::from_integer(year),
            Quarter => Value::from_integer((i64::from(dt.month()) + 2) / 3),
            Month => Value::from_integer(dt.month().into()),
            Day => Value::from_integer(dt.day().into()),
            Hour => Value::from_integer(dt.hour().into()),
            Minute => Value::from_integer(dt.minute().into()),
            Second => {
                Value::from_float(f64::from(dt.second()) + nanosecond as f64 / 1_000_000_000_f64)
            }
            MilliSecond | Milli => Value::from_integer(nanosecond / 1_000_000 % 1_000),
            MicroSecond | Micro => Value::from_integer(nanosecond / 1_000 % 1_000_000),
            NanoSecond | Nano => Value::from_integer(nanosecond % 1_000_000_000),
            IsoYear => Value::from_integer(dt.iso_week_date().year().into()),
            IsoWeek => Value::from_integer(dt.iso_week_date().week().into()),
            IsoDow => Value::from_integer(dt.weekday().since(Weekday::Sunday).into()),
            YearDay => Value::from_integer(dt.day_of_year().into()),
            WeekDay => Value::from_integer(dt.weekday().to_sunday_zero_offset().into()),
            Epoch => {
                Value::from_float(self.to_unix() as f64 + nanosecond as f64 / 1_000_000_000_f64)
            }
        }
    }

    pub(super) fn to_unix(self) -> i64 {
        self.seconds
    }

    pub(super) fn to_unix_milli(self) -> i64 {
        self.unix_floor(1_000_000)
    }

    pub(super) fn to_unix_micro(self) -> i64 {
        self.unix_floor(1_000)
    }

    pub(super) fn to_unix_nano(self) -> Option<i64> {
        self.seconds
            .checked_mul(NANOS_PER_SECOND.into())?
            .checked_add(self.nanoseconds.into())
    }

    /// The number of whole `unit_nanos` since the Unix epoch, rounded down.
    /// `unit_nanos` must divide a second.
    fn unix_floor(&self, unit_nanos: i32) -> i64 {
        // The range of DateTime in microseconds fits in i64.
        self.seconds * i64::from(NANOS_PER_SECOND / unit_nanos)
            + i64::from(self.nanoseconds / unit_nanos)
    }

    /// The civil date and time in UTC.
    fn datetime(&self) -> DateTime {
        let since = self.since_epoch();
        match Timestamp::from_duration(since) {
            Ok(timestamp) => Offset::UTC.to_datetime(timestamp),
            // DateTime holds about a day more than Timestamp at each end.
            Err(_) => UNIX_EPOCH
                .checked_add(since)
                .expect("a Time is in the range of DateTime"),
        }
    }

    fn from_datetime(dt: DateTime) -> Self {
        Self::after_epoch(dt.duration_since(UNIX_EPOCH))
            .expect("a DateTime is in the range of Time")
    }

    fn since_epoch(&self) -> SignedDuration {
        SignedDuration::new(self.seconds, self.nanoseconds)
    }

    /// The time `duration` after the Unix epoch, or None if it is out of
    /// range.
    fn after_epoch(duration: SignedDuration) -> Option<Self> {
        // The seconds and the nanoseconds of a SignedDuration have the same
        // sign.
        let (seconds, nanoseconds) = (duration.as_secs(), duration.subsec_nanos());
        if nanoseconds < 0 {
            Self::in_range(seconds.checked_sub(1)?, nanoseconds + NANOS_PER_SECOND)
        } else {
            Self::in_range(seconds, nanoseconds)
        }
    }

    fn in_range(seconds: i64, nanoseconds: i32) -> Option<Self> {
        (MIN_SECONDS..=MAX_SECONDS)
            .contains(&seconds)
            .then_some(Self {
                seconds,
                nanoseconds,
            })
    }
}

/// `dt` moved by `months` months, or None if the result is out of range. A
/// day past the end of the new month becomes its last day.
fn add_months(dt: DateTime, months: i64) -> Option<DateTime> {
    let span = Span::new().try_months(months).ok()?;
    dt.checked_add(span).ok()
}

/// Reads `YYYY-MM-DDTHH:MM:SS[.fraction](Z|+HH:MM|-HH:MM)`, the date and time
/// of RFC 3339. The `T` may also be `t` or a space, and the `Z` may be `z`.
/// Digits of the fraction after the ninth are ignored. Second 60, a leap
/// second, is not read, because `DateTime` has no leap seconds. Returns the
/// date and time in UTC.
fn parse_rfc3339(text: &str) -> Option<DateTime> {
    let bytes = text.as_bytes();
    let number = |start: usize, len: usize| -> Option<i64> {
        let digits = bytes.get(start..start + len)?;
        digits.iter().try_fold(0i64, |n, &b| {
            b.is_ascii_digit().then(|| n * 10 + i64::from(b - b'0'))
        })
    };
    let byte_is =
        |index: usize, accept: &[u8]| bytes.get(index).is_some_and(|b| accept.contains(b));
    let year = number(0, 4)?;
    let month = number(5, 2)?;
    let day = number(8, 2)?;
    let hour = number(11, 2)?;
    let minute = number(14, 2)?;
    let second = number(17, 2)?;
    let separators_match = byte_is(4, b"-")
        && byte_is(7, b"-")
        && byte_is(10, b"Tt ")
        && byte_is(13, b":")
        && byte_is(16, b":");
    if !separators_match {
        return None;
    }

    let mut rest = &text[19..];
    let mut nanosecond = 0;
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        for (i, b) in fraction
            .bytes()
            .take(9)
            .take_while(u8::is_ascii_digit)
            .enumerate()
        {
            nanosecond += i64::from(b - b'0') * 10i64.pow(8 - i as u32);
        }
        rest = &fraction[digits..];
    }

    let offset = match rest {
        "Z" | "z" => 0,
        _ => {
            let (negative, rest) = if let Some(rest) = rest.strip_prefix('+') {
                (false, rest)
            } else if let Some(rest) = rest.strip_prefix(['-', '\u{2212}']) {
                (true, rest)
            } else {
                return None;
            };
            let bytes = rest.as_bytes();
            let [h1, h2, b':', m1, m2] = *bytes else {
                return None;
            };
            if ![h1, h2, m1, m2].iter().all(u8::is_ascii_digit) {
                return None;
            }
            let hours = i64::from(h1 - b'0') * 10 + i64::from(h2 - b'0');
            let minutes = i64::from(m1 - b'0') * 10 + i64::from(m2 - b'0');
            if hours > 23 || minutes > 59 {
                return None;
            }
            let offset = hours * 3600 + minutes * 60;
            if negative {
                -offset
            } else {
                offset
            }
        }
    };

    let local = DateTime::new(
        year.try_into().ok()?,
        month.try_into().ok()?,
        day.try_into().ok()?,
        hour.try_into().ok()?,
        minute.try_into().ok()?,
        second.try_into().ok()?,
        nanosecond.try_into().ok()?,
    )
    .ok()?;
    local.checked_sub(SignedDuration::from_secs(offset)).ok()
}

/// Whether the seconds of text that `strptime` read with a format ending in
/// `:%S` are 60. `strptime` reads second 60 as 59, so its result cannot tell.
/// The seconds are the field after the last colon, which `%S` reads after
/// any whitespace.
fn is_second_60(text: &str) -> bool {
    text.rsplit(':')
        .next()
        .is_some_and(|seconds| seconds.trim_start() == "60")
}

/// Writes the date as `YYYY-MM-DD`. A negative year is written with its sign
/// and at least 4 digits, as ISO 8601 writes it.
fn push_date(out: &mut String, dt: DateTime) {
    let year = dt.year();
    if year < 0 {
        write!(out, "{year:05}").unwrap();
    } else {
        write!(out, "{year:04}").unwrap();
    }
    write!(out, "-{:02}-{:02}", dt.month(), dt.day()).unwrap();
}

/// Writes the time of day as `HH:MM:SS`.
fn push_clock(out: &mut String, dt: DateTime) {
    write!(
        out,
        "{:02}:{:02}:{:02}",
        dt.hour(),
        dt.minute(),
        dt.second()
    )
    .unwrap();
}

impl Sub for Time {
    type Output = Duration;
    fn sub(self, rhs: Self) -> Self::Output {
        // Both differences are far from overflow, and SignedDuration::new
        // gives the seconds and the nanoseconds the same sign.
        Duration {
            inner: SignedDuration::new(
                self.seconds - rhs.seconds,
                self.nanoseconds - rhs.nanoseconds,
            ),
        }
    }
}

impl From<i64> for Duration {
    fn from(value: i64) -> Self {
        Self {
            inner: SignedDuration::from_nanos(value),
        }
    }
}

impl Deref for Duration {
    type Target = SignedDuration;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_date_out_of_range_returns_none() {
        // make_date(1, 4, 1453556443)
        assert!(Time::time_date(1, 4, 1453556443, 0, 0, 0, 0)
            .unwrap()
            .is_none());
        // make_timestamp(2024, 1, 1453556443, 0, 0, 0)
        assert!(Time::time_date(2024, 1, 1453556443, 0, 0, 0, 0)
            .unwrap()
            .is_none());
        // make_date(40, 1, -2147483648)
        assert!(Time::time_date(40, 1, -2147483648, 0, 0, 0, 0)
            .unwrap()
            .is_none());
        // make_date(-2147483648, 1, 1) and make_date(2000, -2147483648, 1)
        assert!(Time::time_date(i32::MIN, 1, 1, 0, 0, 0, 0)
            .unwrap()
            .is_none());
        assert!(Time::time_date(2000, i32::MIN, 1, 0, 0, 0, 0)
            .unwrap()
            .is_none());
        assert!(Time::time_date(2000, 1, i64::MIN, 0, 0, 0, 0)
            .unwrap()
            .is_none());
        // the same overflow through the hour argument
        assert!(Time::time_date(2024, 1, 1, 24 * 1453556443, 0, 0, 0)
            .unwrap()
            .is_none());
        assert!(Time::time_date(10000, 1, 1, 0, 0, 0, 0).unwrap().is_none());
    }

    #[test]
    fn time_date_large_day_in_range() {
        assert!(Time::time_date(1, 4, 3_000_000, 0, 0, 0, 0)
            .unwrap()
            .is_some());
    }

    #[test]
    fn time_date_range_ends() {
        let first = Time::time_date(-9999, 1, 1, 0, 0, 0, 0).unwrap().unwrap();
        assert_eq!(first.fmt_iso(0).unwrap(), "-9999-01-01T00:00:00Z");
        let last = Time::time_date(9999, 12, 31, 23, 59, 59, 999_999_999)
            .unwrap()
            .unwrap();
        assert_eq!(last.fmt_iso(0).unwrap(), "9999-12-31T23:59:59.999999999Z");
        // Each blob decodes to the time that it was made from.
        for time in [first, last] {
            let blob = time.into_blob().to_blob().unwrap();
            assert_eq!(Time::try_from(blob).unwrap(), time);
        }
        assert_eq!(first, Time::from_datetime(DateTime::MIN));
        assert_eq!(first.seconds, MIN_SECONDS);
        assert_eq!(last, Time::from_datetime(DateTime::MAX));
        assert_eq!(last.seconds, MAX_SECONDS);
        assert_eq!(Time::from_unix(MIN_SECONDS - 1, 999_999_999), None);
        assert_eq!(Time::from_unix(MAX_SECONDS + 1, 0), None);
    }

    #[test]
    fn time_add_date_out_of_range_is_error() {
        let t = || Time::time_date(2024, 1, 1, 0, 0, 0, 0).unwrap().unwrap();
        // time_add_date(make_date(2024,1,1), 0, 0, 1453556443)
        assert!(t().time_add_date(0, 0, 1453556443).is_err());
        assert!(t().time_add_date(0, 0, i64::MAX).is_err());
        // time_add_date(make_date(2024,1,1), 2147483647)
        assert!(t().time_add_date(i32::MAX, 0, 0).is_err());
        assert!(t().time_add_date(i32::MIN, 0, 0).is_err());
        // normal case still works
        let t2 = t().time_add_date(1, 1, 1).unwrap();
        assert_eq!(t2.get_second(), 0);
    }

    #[test]
    fn long_durations_reach_the_whole_range() {
        // More days than the range has after the Unix epoch.
        let t = Time::time_date(-9999, 1, 1, 0, 0, 0, 0).unwrap().unwrap();
        let t = t.time_add_date(0, 0, 7_000_000).unwrap();
        assert_eq!(t.fmt_date(0).unwrap(), "9166-05-09");
        let t = t.time_add_date(0, 0, -7_000_000).unwrap();
        assert_eq!(t.fmt_date(0).unwrap(), "-9999-01-01");
    }

    #[test]
    fn time_add_date_clamps_the_day_after_each_step() {
        let t = Time::time_date(2024, 2, 29, 0, 0, 0, 0).unwrap().unwrap();
        // 2025-02-28 after the year, then 2025-03-28 after the month.
        let t = t.time_add_date(1, 1, 0).unwrap();
        assert_eq!(t.fmt_date(0).unwrap(), "2025-03-28");
    }

    #[test]
    fn add_duration_out_of_range_returns_none() {
        // time_add(time_date(-9999,1,1), -9223372036854775807)
        let t = Time::time_date(-9999, 1, 1, 0, 0, 0, 0).unwrap().unwrap();
        assert!(t
            .add_duration(Duration::from(-9223372036854775807))
            .is_none());
        assert!(t.add_duration(Duration::from(1)).is_some());
    }

    #[test]
    fn negative_unix_times_round_down() {
        let t = Time::from_unix_nano(-1_500_000_000);
        assert_eq!(t.to_unix(), -2);
        assert_eq!(t.to_unix_milli(), -1_500);
        assert_eq!(t.get_nanosecond(), 500_000_000);
        assert_eq!(t.fmt_iso(0).unwrap(), "1969-12-31T23:59:58.500000000Z");
    }

    #[test]
    fn rfc3339() {
        let parse =
            |text| parse_rfc3339(text).map(|dt| Time::from_datetime(dt).fmt_iso(0).unwrap());
        let utc = Some("2011-11-18T15:56:35.666777888Z".to_string());
        assert_eq!(parse("2011-11-18T15:56:35.666777888Z"), utc);
        assert_eq!(parse("2011-11-18t19:26:35.666777888+03:30"), utc);
        assert_eq!(parse("2011-11-18 12:26:35.6667778889-03:30"), utc);
        assert_eq!(parse("2011-11-18T12:26:35.666777888\u{2212}03:30"), utc);
        for bad in [
            "2016-12-31T23:59:60Z",
            "2011-11-18T15:56:35",
            "2011-11-18T15:56:35.Z",
            "2011-11-18T15:56:35+24:00",
            "2011-11-18T15:56:35+0330",
            "2011-11-18T15:56Z",
            "2011-11-18T15:56:35Z ",
            "02011-11-18T15:56:35Z",
            "2011-11-31T15:56:35Z",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn parse_rejects_second_60() {
        let parse = |text| Time::parse(text).map(|t| t.fmt_iso(0).unwrap());
        for leap in [
            "2016-12-31T23:59:60Z",
            "2016-12-31 23:59:60",
            "2016-12-31 23:59: 60",
            "23:59:60",
        ] {
            assert_eq!(parse(leap), None, "{leap}");
        }
        assert_eq!(
            parse("2016-12-31 23:59:59"),
            Some("2016-12-31T23:59:59Z".to_string())
        );
        assert_eq!(
            parse("2060-06-06 06:06:06"),
            Some("2060-06-06T06:06:06Z".to_string())
        );
        assert_eq!(parse("6:6:6"), Some("0001-01-01T06:06:06Z".to_string()));
    }

    #[test]
    fn offset_is_rounded_to_the_minute() {
        let t = Time::from_unix(0, 0).unwrap();
        assert_eq!(t.fmt_iso(29).unwrap(), "1970-01-01T00:00:29+00:00");
        assert_eq!(t.fmt_iso(-30).unwrap(), "1969-12-31T23:59:30-00:01");
        assert_eq!(t.fmt_iso(86_399).unwrap(), "1970-01-01T23:59:59+24:00");
        assert!(t.fmt_iso(86_400).is_err());
    }
}
