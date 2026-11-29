//! `isValidDate()`: read the date as `DateTimeImmutable::createFromFormat()` does, then require
//! that formatting the result gives the input back and that the date exists.

use std::borrow::Cow;
use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

/// A date format in PHP's `createFromFormat()` notation, limited to the numeric characters.
///
/// | Character | Meaning | PHP reads | PHP writes |
/// |---|---|---|---|
/// | `d`, `j` | day of the month | 1 or 2 digits | `d` 2 digits, `j` no padding |
/// | `m`, `n` | month | 1 or 2 digits | `m` 2 digits, `n` no padding |
/// | `Y` | year | 1 to 4 digits | at least 4 digits |
/// | `y` | year | 1 or 2 digits, 00-69 as 20xx, 70-99 as 19xx | 2 digits |
/// | `H`, `G` | hour, 24-hour clock | 1 or 2 digits | `H` 2 digits, `G` no padding |
/// | `h`, `g` | hour, 12-hour clock | 1 or 2 digits, at most 12 | `h` 2 digits, `g` no padding |
/// | `i`, `s` | minute, second | exactly 2 digits | 2 digits |
/// | `A`, `a` | meridian, after an hour | AM or PM in any case | `A` AM/PM, `a` am/pm |
/// | `\x` | the literal byte `x` | | |
///
/// Any other byte is a literal, except PHP's other format characters
/// (`D l N S w z W F M t L o X x B u v e I O P p T Z c r U ! | + * ? #`), which
/// [`DateFormat::new`] rejects.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DateFormat(Cow<'static, [Token]>);

/// One character of a [`DateFormat`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Token {
    /// `d`: day, 2 digits.
    Day,
    /// `j`: day, no padding.
    DayUnpadded,
    /// `m`: month, 2 digits.
    Month,
    /// `n`: month, no padding.
    MonthUnpadded,
    /// `Y`: year, at least 4 digits.
    Year,
    /// `y`: year, 2 digits.
    YearTwoDigits,
    /// `H`: hour of the 24-hour clock, 2 digits.
    Hour,
    /// `G`: hour of the 24-hour clock, no padding.
    HourUnpadded,
    /// `h`: hour of the 12-hour clock, 2 digits.
    TwelveHour,
    /// `g`: hour of the 12-hour clock, no padding.
    TwelveHourUnpadded,
    /// `i`: minute, 2 digits.
    Minute,
    /// `s`: second, 2 digits.
    Second,
    /// `A`: AM or PM.
    MeridianUpper,
    /// `a`: am or pm.
    MeridianLower,
    /// A space: reads any run of spaces, tabs, NBSP and NNBSP, even an empty one; writes one space.
    Whitespace,
    /// Any byte that must appear as it is.
    Literal(u8),
}

/// The whitespace a format space reads, as timelib's `timelib_eat_spaces()` does.
const WHITESPACE: [&[u8]; 4] = [b" ", b"\t", b"\xC2\xA0", b"\xE2\x80\xAF"];

/// Why [`DateFormat::new`] rejects a format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DateFormatError {
    /// A PHP format character that this crate does not read, at a byte offset in the format.
    Unsupported {
        /// The format character.
        character: u8,
        /// Its byte offset in the format.
        offset: usize,
    },
    /// A backslash at the end of the format, with no character to escape.
    TrailingBackslash,
}

impl fmt::Display for DateFormatError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported { character, offset } => write!(
                formatter,
                "the date format character {:?} at byte {offset} is not supported",
                char::from(*character),
            ),
            Self::TrailingBackslash => formatter.write_str("the date format ends in a backslash"),
        }
    }
}

impl std::error::Error for DateFormatError {}

impl DateFormat {
    /// `Y-m-d H:i:s`, the default format of `isValidDate()`.
    pub const DEFAULT: Self = Self(Cow::Borrowed(&[
        Token::Year,
        Token::Literal(b'-'),
        Token::Month,
        Token::Literal(b'-'),
        Token::Day,
        Token::Whitespace,
        Token::Hour,
        Token::Literal(b':'),
        Token::Minute,
        Token::Literal(b':'),
        Token::Second,
    ]));

    /// Reads a format in PHP's notation; see [`DateFormat`] for the characters.
    ///
    /// # Errors
    ///
    /// [`DateFormatError::Unsupported`] for a PHP format character outside the numeric set, and
    /// [`DateFormatError::TrailingBackslash`] for a backslash with nothing after it.
    ///
    /// ```
    /// use stringmanipulation::{DateFormat, DateFormatError};
    ///
    /// assert!(DateFormat::new("d/m/Y").is_ok());
    /// assert_eq!(DateFormat::new("D, d M Y"), Err(DateFormatError::Unsupported { character: b'D', offset: 0 }));
    /// ```
    pub fn new(format: impl AsRef<[u8]>) -> Result<Self, DateFormatError> {
        let mut tokens = Vec::new();
        let mut characters = format.as_ref().iter().copied().enumerate();
        while let Some((offset, character)) = characters.next() {
            tokens.push(match character {
                b'd' => Token::Day,
                b'j' => Token::DayUnpadded,
                b'm' => Token::Month,
                b'n' => Token::MonthUnpadded,
                b'Y' => Token::Year,
                b'y' => Token::YearTwoDigits,
                b'H' => Token::Hour,
                b'G' => Token::HourUnpadded,
                b'h' => Token::TwelveHour,
                b'g' => Token::TwelveHourUnpadded,
                b'i' => Token::Minute,
                b's' => Token::Second,
                b'A' => Token::MeridianUpper,
                b'a' => Token::MeridianLower,
                b' ' => Token::Whitespace,
                b'\\' => Token::Literal(
                    characters
                        .next()
                        .ok_or(DateFormatError::TrailingBackslash)?
                        .1,
                ),
                _ if b"DlNSwzWFMtLoXxBuvIOPpTeZcrU!|+*?#".contains(&character) => {
                    return Err(DateFormatError::Unsupported { character, offset });
                }
                _ => Token::Literal(character),
            });
        }

        Ok(Self(Cow::Owned(tokens)))
    }
}

/// A proleptic Gregorian date and time, in the fields PHP's `date_parse()` gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DateTime {
    /// The year; 0 and below are years BCE.
    pub(crate) year: i64,
    /// The month, 1 to 12 once normalised.
    pub(crate) month: i64,
    /// The day of the month, from 1 once normalised.
    pub(crate) day: i64,
    /// The hour, 0 to 23 once normalised.
    pub(crate) hour: i64,
    /// The minute, 0 to 59 once normalised.
    pub(crate) minute: i64,
    /// The second, 0 to 59 once normalised.
    pub(crate) second: i64,
}

/// The fields a format sets; the rest come from the current time, as in PHP.
#[derive(Default)]
struct Parsed {
    /// The year, when the format has `Y` or `y`.
    year: Option<i64>,
    /// The month, when the format has `m` or `n`.
    month: Option<i64>,
    /// The day, when the format has `d` or `j`.
    day: Option<i64>,
    /// The hour, when the format has `H`, `G`, `h` or `g`.
    hour: Option<i64>,
    /// The minute, when the format has `i`.
    minute: Option<i64>,
    /// The second, when the format has `s`.
    second: Option<i64>,
}

/// The current time in UTC, PHP's default timezone.
pub(crate) fn now() -> DateTime {
    // A clock before 1970 is a broken clock; the epoch keeps the result defined.
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());

    from_unix_seconds(i64::try_from(seconds).unwrap_or(i64::MAX))
}

/// `isValidDate()` against a given current time, which fills the fields `format` leaves out.
pub(crate) fn is_valid(date: &[u8], format: &DateFormat, now: DateTime) -> bool {
    // PHP throws a ValueError for a NUL byte in the date; false is the result that rejects it.
    if date.contains(&0) {
        return false;
    }

    let Some(parsed) = parse(date, format) else {
        return false;
    };

    // timelib sets the unparsed time fields to 0 once one time field is parsed.
    let has_time = parsed.hour.is_some() || parsed.minute.is_some() || parsed.second.is_some();
    let (hour, minute, second) = if has_time {
        (
            parsed.hour.unwrap_or(0),
            parsed.minute.unwrap_or(0),
            parsed.second.unwrap_or(0),
        )
    } else {
        (now.hour, now.minute, now.second)
    };

    // A month outside 1 to 12 carries into the year in PHP, so it never formats back as written.
    let month = parsed.month.unwrap_or(now.month);
    if !(1..=12).contains(&month) {
        return false;
    }

    // checkdate() takes years 1 to 32767, and with a real clock's day of 1 to 31, normalising
    // moves the year by one at most, so a year further out is never valid. Only `now` can give
    // one, from a clock past the year 292 billion; it would also overflow days_from_civil.
    let year = parsed.year.unwrap_or(now.year);
    if !(0..=32_768).contains(&year) {
        return false;
    }

    let Some(normalised) = normalise(DateTime {
        year,
        month,
        day: parsed.day.unwrap_or(now.day),
        hour,
        minute,
        second,
    }) else {
        return false;
    };

    write(normalised, format) == date && is_valid_time_part(normalised)
}

/// The private `isValidTimePart()`: `checkdate()` plus the hour, minute and second ranges.
pub(crate) fn is_valid_time_part(parts: DateTime) -> bool {
    let valid_date = (1..=32_767).contains(&parts.year)
        && (1..=12).contains(&parts.month)
        && parts.day >= 1
        && parts.day <= days_in_month(parts.year, parts.month);

    valid_date
        && (0..=23).contains(&parts.hour)
        && (0..=59).contains(&parts.minute)
        && (0..=59).contains(&parts.second)
}

/// Reads `date` with `format` as timelib's `parse_from_format()` does for the supported
/// characters. Like PHP, it fails when the input ends before the format ("Not enough data
/// available to satisfy format") and when input is left after it ("Trailing data").
fn parse(date: &[u8], format: &DateFormat) -> Option<Parsed> {
    let mut parsed = Parsed::default();
    let mut rest = date;
    for token in format.0.iter() {
        if rest.is_empty() {
            return None;
        }

        match *token {
            Token::Day | Token::DayUnpadded => parsed.day = Some(number(&mut rest, 2)?),
            Token::Month | Token::MonthUnpadded => parsed.month = Some(number(&mut rest, 2)?),
            Token::Year => parsed.year = Some(number(&mut rest, 4)?),
            Token::YearTwoDigits => {
                let year = number(&mut rest, 2)?;
                parsed.year = Some(if year < 70 { year + 2000 } else { year + 1900 });
            }
            Token::Hour | Token::HourUnpadded => parsed.hour = Some(number(&mut rest, 2)?),
            Token::TwelveHour | Token::TwelveHourUnpadded => {
                // PHP stops with "Hour cannot be higher than 12".
                let hour = number(&mut rest, 2)?;
                if hour > 12 {
                    return None;
                }

                parsed.hour = Some(hour);
            }
            Token::Minute => parsed.minute = Some(two_digits(&mut rest)?),
            Token::Second => parsed.second = Some(two_digits(&mut rest)?),
            Token::MeridianUpper | Token::MeridianLower => {
                // PHP stops with "Meridian can only come after an hour has been found".
                let hour = parsed.hour?;
                let (meridian, after) = rest.split_first_chunk::<2>()?;
                let is_pm = match meridian.map(|byte| byte.to_ascii_lowercase()) {
                    [b'a', b'm'] => false,
                    [b'p', b'm'] => true,
                    _ => return None,
                };

                rest = after;
                parsed.hour = Some(match (is_pm, hour) {
                    (false, 12) => 0,
                    (true, 12) | (false, _) => hour,
                    (true, _) => hour + 12,
                });
            }
            Token::Whitespace => {
                while let Some(after) = WHITESPACE
                    .iter()
                    .find_map(|space| rest.strip_prefix(*space))
                {
                    rest = after;
                }
            }
            Token::Literal(expected) => {
                let (&first, after) = rest.split_first()?;
                rest = (first == expected).then_some(after)?;
            }
        }
    }

    rest.is_empty().then_some(parsed)
}

/// Reads 1 to `max` digits, as timelib's `timelib_get_nr()` does after its digit check.
fn number(rest: &mut &[u8], max: usize) -> Option<i64> {
    let length = rest
        .iter()
        .take(max)
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if length == 0 {
        return None;
    }

    let (digits, after) = rest.split_at_checked(length)?;
    *rest = after;

    Some(
        digits
            .iter()
            .fold(0, |value, digit| value * 10 + i64::from(digit - b'0')),
    )
}

/// Reads the exactly two digits that `i` and `s` require.
fn two_digits(rest: &mut &[u8]) -> Option<i64> {
    let (pair, after) = rest.split_first_chunk::<2>()?;
    if !pair.iter().all(u8::is_ascii_digit) {
        return None;
    }

    *rest = after;
    Some(
        pair.iter()
            .fold(0, |value, digit| value * 10 + i64::from(digit - b'0')),
    )
}

/// Carries seconds into minutes, minutes into hours and hours into days, and moves days across
/// month ends, as PHP does with 31 April or hour 24. The month is already 1 to 12 and the year 0
/// to 32768. `None` when the result is past `i64` seconds, which only fields from a broken clock
/// reach; the sum is in `i128`, where every `i64` field fits.
fn normalise(date: DateTime) -> Option<DateTime> {
    let days = i128::from(days_from_civil(date.year, date.month, 1)) + i128::from(date.day) - 1;
    let seconds = days * 86_400
        + i128::from(date.hour) * 3600
        + i128::from(date.minute) * 60
        + i128::from(date.second);

    i64::try_from(seconds).ok().map(from_unix_seconds)
}

/// The date and time for seconds since 1970-01-01 00:00:00 UTC.
const fn from_unix_seconds(seconds: i64) -> DateTime {
    let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
    let time = seconds.rem_euclid(86_400);

    DateTime {
        year,
        month,
        day,
        hour: time / 3600,
        minute: time / 60 % 60,
        second: time % 60,
    }
}

/// Writes `date` with `format`, as `DateTimeImmutable::format()` does for the supported characters.
fn write(date: DateTime, format: &DateFormat) -> Vec<u8> {
    let twelve_hour = if date.hour % 12 == 0 {
        12
    } else {
        date.hour % 12
    };
    let meridian = if date.hour < 12 { "AM" } else { "PM" };
    let mut out = Vec::new();
    for token in format.0.iter() {
        let text = match *token {
            Token::Day => format!("{:02}", date.day),
            Token::DayUnpadded => date.day.to_string(),
            Token::Month => format!("{:02}", date.month),
            Token::MonthUnpadded => date.month.to_string(),
            // A year below 1 fails checkdate() whatever it formats as, so it needs no sign.
            Token::Year => format!("{:04}", date.year),
            Token::YearTwoDigits => format!("{:02}", date.year.rem_euclid(100)),
            Token::Hour => format!("{:02}", date.hour),
            Token::HourUnpadded => date.hour.to_string(),
            Token::TwelveHour => format!("{twelve_hour:02}"),
            Token::TwelveHourUnpadded => twelve_hour.to_string(),
            Token::Minute => format!("{:02}", date.minute),
            Token::Second => format!("{:02}", date.second),
            Token::MeridianUpper => meridian.to_owned(),
            Token::MeridianLower => meridian.to_ascii_lowercase(),
            Token::Whitespace => {
                out.push(b' ');
                continue;
            }
            Token::Literal(byte) => {
                out.push(byte);
                continue;
            }
        };
        out.extend_from_slice(text.as_bytes());
    }

    out
}

/// Days in a proleptic Gregorian month.
const fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant's algorithm).
const fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;

    era * 146_097 + day_of_era - 719_468
}

/// The proleptic Gregorian date for days since 1970-01-01 (Howard Hinnant's algorithm).
const fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + if month <= 2 { 1 } else { 0 };

    (year, month, day)
}

#[cfg(kani)]
mod proofs {
    use super::{
        DateFormat, DateTime, Token, days_in_month, is_valid, is_valid_time_part, normalise,
        number, parse, two_digits,
    };

    /// The Gregorian leap-year rule, written out.
    fn leap(year: i64) -> bool {
        (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
    }

    /// The month lengths `checkdate()` uses, as a table.
    fn month_length(year: i64, month: i64) -> i64 {
        const LENGTHS: [i64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        let index = usize::try_from(month - 1).unwrap();
        LENGTHS[index] + i64::from(month == 2 && leap(year))
    }

    /// For every year and every month 1 to 12, `days_in_month` equals the table plus the
    /// leap day. Bound: the year is within checkdate()'s 1 to 32767 plus one either side, as
    /// division of a full `i64` by a constant took the solver past 1 GB in earlier proofs.
    #[kani::proof]
    fn days_in_month_matches_checkdate() {
        let year: i64 = kani::any();
        let month: i64 = kani::any();
        kani::assume((0..=32_768).contains(&year) && (1..=12).contains(&month));
        kani::cover!(
            month == 2 && year % 100 == 0 && year % 400 != 0,
            "a century"
        );
        assert_eq!(days_in_month(year, month), month_length(year, month));
    }

    /// For every date and time with a year in 0 to 32768 and any other fields,
    /// `is_valid_time_part` equals `checkdate()` plus the clock ranges. Bound: the year.
    #[kani::proof]
    fn is_valid_time_part_matches_checkdate() {
        let parts = DateTime {
            year: kani::any(),
            month: kani::any(),
            day: kani::any(),
            hour: kani::any(),
            minute: kani::any(),
            second: kani::any(),
        };
        kani::assume((0..=32_768).contains(&parts.year));
        let date = parts.year >= 1
            && parts.year <= 32_767
            && parts.month >= 1
            && parts.month <= 12
            && parts.day >= 1
            && parts.day <= month_length(parts.year, parts.month);
        let time = parts.hour >= 0
            && parts.hour < 24
            && parts.minute >= 0
            && parts.minute < 60
            && parts.second >= 0
            && parts.second < 60;
        kani::cover!(date && time && parts.day == 29, "a leap day");
        assert_eq!(is_valid_time_part(parts), date && time);
    }

    /// `number` on `N` symbolic bytes with at most `max` digits reads the leading digits,
    /// up to `max`, as a decimal number and leaves the rest; with no leading digit it reads
    /// nothing and leaves the input.
    fn check_number<const N: usize>(max: usize) {
        let input: [u8; N] = kani::any();
        let mut digits = 0;
        let mut value = 0;
        while digits < max && digits < N && input[digits].is_ascii_digit() {
            value = value * 10 + i64::from(input[digits] - b'0');
            digits += 1;
        }
        let mut rest = &input[..];
        let read = number(&mut rest, max);
        kani::cover!(digits == max, "as many digits as allowed");
        if digits == 0 {
            assert_eq!(read, None);
            assert_eq!(rest.len(), N);
        } else {
            assert_eq!(read, Some(value));
            assert_eq!(rest.len(), N - digits);
        }
    }

    /// `check_number` for 3 bytes with 2 digits at most, as `d`, `m`, `H` and `y` read.
    #[kani::proof]
    #[kani::unwind(5)]
    fn number_reads_two_digits() {
        check_number::<3>(2);
    }

    /// `check_number` for 5 bytes with 4 digits at most, as `Y` reads.
    #[kani::proof]
    #[kani::unwind(7)]
    fn number_reads_four_digits() {
        check_number::<5>(4);
    }

    /// For every input of 0 to 3 bytes, `two_digits` reads exactly two leading digits or
    /// nothing, and leaves the input when it reads nothing.
    #[kani::proof]
    #[kani::unwind(5)]
    fn two_digits_reads_exactly_two() {
        let buffer: [u8; 3] = kani::any();
        let length: usize = kani::any();
        kani::assume(length <= 3);
        let input = &buffer[..length];
        let mut rest = input;
        let read = two_digits(&mut rest);
        let both = length >= 2 && input[0].is_ascii_digit() && input[1].is_ascii_digit();
        kani::cover!(both && length == 3, "two digits and more");
        if both {
            assert_eq!(
                read,
                Some(i64::from(input[0] - b'0') * 10 + i64::from(input[1] - b'0'))
            );
            assert_eq!(rest.len(), length - 2);
        } else {
            assert_eq!(read, None);
            assert_eq!(rest.len(), length);
        }
    }

    /// For every real time on 29 February 2024, `normalise` returns the date and time as they
    /// are. Bound: one date. With a symbolic date as well the run passed 600 s, so the unit
    /// test `normalise_keeps_every_real_date` checks every date of years 1 to 32767.
    #[kani::proof]
    #[kani::solver(kissat)]
    fn normalise_keeps_a_real_time() {
        let date = DateTime {
            year: 2024,
            month: 2,
            day: 29,
            hour: kani::any(),
            minute: kani::any(),
            second: kani::any(),
        };
        kani::assume(is_valid_time_part(date));
        kani::cover!(
            date.hour == 23 && date.minute == 59 && date.second == 59,
            "the last second"
        );
        assert_eq!(normalise(date), Some(date));
    }

    // No proof for `write`: `format!` of one minute, on any real date and time and the one
    // token `i`, took the solver past 1 GB in 10 s. The golden replay checks it on every PHP
    // case that `is_valid_date` makes, and the fuzz target `php_differential` against PHP.

    /// A stand-in for `write`, whose `format!` calls took the solver past 1 GB. `write` holds
    /// no arithmetic that can overflow (`%` and `rem_euclid` by constants), so the proof below
    /// loses nothing about overflow; it does lose the comparison with the date.
    fn written(_: DateTime, _: &DateFormat) -> Vec<u8> {
        Vec::new()
    }

    /// For every field a date can give (year 0 to 9999, month 1 to 12, day, hour, minute and
    /// second 0 to 99), `normalise` gives a real date and time, carrying overflow into the
    /// next field. Bound: those ranges, the ones `number` and `two_digits` allow.
    #[kani::proof]
    #[kani::solver(kissat)]
    fn normalise_gives_a_real_time() {
        let date = DateTime {
            year: kani::any(),
            month: kani::any(),
            day: kani::any(),
            hour: kani::any(),
            minute: kani::any(),
            second: kani::any(),
        };
        kani::assume((0..=9_999).contains(&date.year) && (1..=12).contains(&date.month));
        kani::assume((0..=99).contains(&date.day) && (0..=99).contains(&date.hour));
        kani::assume((0..=99).contains(&date.minute) && (0..=99).contains(&date.second));
        let normalised = normalise(date).unwrap();
        kani::cover!(
            date.day == 0 && date.month == 1,
            "back into the year before"
        );
        assert!((1..=12).contains(&normalised.month));
        assert!(
            normalised.day >= 1
                && normalised.day <= month_length(normalised.year, normalised.month)
        );
        assert!((0..24).contains(&normalised.hour));
        assert!((0..60).contains(&normalised.minute) && (0..60).contains(&normalised.second));
    }

    /// Every format token, plus a literal of any byte.
    fn token() -> Token {
        const TOKENS: [Token; 15] = [
            Token::Day,
            Token::DayUnpadded,
            Token::Month,
            Token::MonthUnpadded,
            Token::Year,
            Token::YearTwoDigits,
            Token::Hour,
            Token::HourUnpadded,
            Token::TwelveHour,
            Token::TwelveHourUnpadded,
            Token::Minute,
            Token::Second,
            Token::MeridianUpper,
            Token::MeridianLower,
            Token::Whitespace,
        ];
        let index: usize = kani::any();
        if index < TOKENS.len() {
            TOKENS[index]
        } else {
            Token::Literal(kani::any())
        }
    }

    /// For every one-token format and every date of 4 bytes or fewer, `parse` does not panic,
    /// and a field it reads is in the range of its digits. Bound: those sizes.
    #[kani::proof]
    #[kani::unwind(6)]
    #[kani::solver(kissat)]
    fn parse_reads_one_token_safely() {
        let buffer: [u8; 4] = kani::any();
        let length: usize = kani::any();
        kani::assume(length <= 4);
        let format = DateFormat(std::borrow::Cow::Owned(vec![token()]));
        let parsed = parse(&buffer[..length], &format);
        kani::cover!(
            parsed.as_ref().is_some_and(|fields| fields.year.is_some()),
            "a year"
        );
        if let Some(fields) = parsed {
            assert!(fields.year.is_none_or(|year| (0..=9_999).contains(&year)));
            assert!(fields.month.is_none_or(|month| (0..=99).contains(&month)));
            assert!(fields.day.is_none_or(|day| (0..=99).contains(&day)));
            assert!(fields.hour.is_none_or(|hour| (0..=99).contains(&hour)));
        }
    }

    /// For every current time, with every field any `i64`, every one-token format and every
    /// date of 2 bytes or fewer, `is_valid` does not panic or overflow. Bound: those sizes;
    /// no bound on the current time. `write` is replaced by `written`.
    #[kani::proof]
    #[kani::unwind(5)]
    #[kani::solver(kissat)]
    #[kani::stub(super::write, written)]
    fn is_valid_never_overflows_for_any_now() {
        let now = DateTime {
            year: kani::any(),
            month: kani::any(),
            day: kani::any(),
            hour: kani::any(),
            minute: kani::any(),
            second: kani::any(),
        };
        let buffer: [u8; 2] = kani::any();
        let length: usize = kani::any();
        kani::assume(length <= 2);
        let format = DateFormat(std::borrow::Cow::Owned(vec![token()]));
        kani::cover!(
            (0..=32_768).contains(&now.year) && now.day > 1_000_000_000_000 && length == 2,
            "a broken clock's day reaches normalise"
        );
        let _ = is_valid(&buffer[..length], &format, now);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DateFormat, DateTime, civil_from_days, days_from_civil, from_unix_seconds, is_valid,
    };

    const NOW: DateTime = DateTime {
        year: 2026,
        month: 11,
        day: 29,
        hour: 16,
        minute: 32,
        second: 23,
    };

    fn valid(date: &str, format: &str, now: DateTime) -> bool {
        is_valid(date.as_bytes(), &DateFormat::new(format).unwrap(), now)
    }

    #[test]
    fn one_time_field_sets_the_others_to_zero() {
        // NOW is 16:32:23, so a time field taken from NOW instead of 0 would not come back.
        assert!(valid("05", "H", NOW));
        assert!(valid("05", "i", NOW));
        assert!(valid("05", "s", NOW));
        assert!(valid("05 00", "i s", NOW));
    }

    #[test]
    fn missing_fields_come_from_the_current_time() {
        // 31 November rolls over to 1 December, as in PHP, so "31" does not come back.
        assert!(!valid("31", "d", NOW));
        assert!(valid("29", "d", NOW));
        assert!(valid("2024", "Y", NOW));
    }

    #[test]
    fn a_missing_field_can_overflow_into_a_field_the_format_leaves_out() {
        // On 29 February, PHP gives 1 March 2023 for "2023", whose year still formats as 2023.
        let leap_day = DateTime {
            year: 2024,
            month: 2,
            day: 29,
            ..NOW
        };
        assert!(valid("2023", "Y", leap_day));
    }

    #[test]
    fn a_clock_far_from_any_real_time_gives_false_without_overflow() {
        // now() gives i64::MAX seconds for a clock past that, about the year 292 billion.
        let far = from_unix_seconds(i64::MAX);
        assert!(!valid("99", "H", far));
        assert!(!valid("05", "i", far));
        for broken in [
            DateTime {
                year: i64::MIN,
                ..NOW
            },
            DateTime {
                year: i64::MAX,
                ..NOW
            },
            DateTime {
                day: i64::MAX,
                ..NOW
            },
            DateTime {
                day: i64::MIN,
                ..NOW
            },
            DateTime {
                hour: i64::MAX,
                minute: i64::MAX,
                second: i64::MAX,
                ..NOW
            },
        ] {
            assert!(!valid("05", "m", broken));
        }
    }

    #[test]
    fn default_format_matches_its_php_spelling() {
        assert_eq!(DateFormat::new("Y-m-d H:i:s").unwrap(), DateFormat::DEFAULT);
    }

    #[test]
    fn normalise_keeps_every_real_date() {
        for year in 1..=32_767 {
            for month in 1..=12 {
                for day in 1..=super::days_in_month(year, month) {
                    let date = DateTime {
                        year,
                        month,
                        day,
                        hour: 23,
                        minute: 59,
                        second: 59,
                    };
                    assert_eq!(super::normalise(date), Some(date));
                }
            }
        }
    }

    #[test]
    fn civil_days_round_trip() {
        for days in -800_000..800_000 {
            let (year, month, day) = civil_from_days(days);
            assert_eq!(days_from_civil(year, month, day), days);
        }
    }
}
