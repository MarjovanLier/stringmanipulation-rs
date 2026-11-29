//! Source: src/date.rs
//!
//! Verus proofs of `days_from_civil` and `civil_from_days` for every input that does not
//! overflow, where the Kani proofs and unit tests cover a bounded range. Verus cannot build
//! the crate, and adding `vstd` would give the crate a dependency, so this file holds copies:
//! each function body is the source body line for line, under a Verus signature with
//! `requires` and `ensures`. The cargo test `verus_copies_match_the_source` fails when a
//! copied body differs from `src/date.rs`.
//!
//! Run with `scripts/prove.sh verus`, which caps memory and time.

use vstd::prelude::*;

verus! {

// Verus 0.2026.11.22 has no specification for `div_euclid` or `rem_euclid`. These two state
// what the Rust documentation states for a positive divisor: the quotient rounds towards
// negative infinity and the remainder is in `0..divisor`, which is Verus's `/` and `%` on
// `int`. They are assumptions Verus does not prove.
pub assume_specification[ <i64>::div_euclid ](x: i64, divisor: i64) -> (quotient: i64)
    requires
        divisor > 0,
    ensures
        quotient == x as int / divisor as int,
;

pub assume_specification[ <i64>::rem_euclid ](x: i64, divisor: i64) -> (remainder: i64)
    requires
        divisor > 0,
    ensures
        remainder == x as int % divisor as int,
;

/// `days_from_civil` over mathematical integers.
pub open spec fn days_spec(year: int, month: int, day: int) -> int {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year / 400;
    let year_of_era = year % 400;
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// `civil_from_days` over mathematical integers.
pub open spec fn civil_spec(days: int) -> (int, int, int) {
    let days = days + 719_468;
    let era = days / 146_097;
    let day_of_era = days % 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + if month <= 2 { 1int } else { 0int };
    (year, month, day)
}

/// Days in a proleptic Gregorian month.
pub open spec fn days_in_month_spec(year: int, month: int) -> int {
    if month == 2 && year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) {
        29
    } else if month == 2 {
        28
    } else if month == 4 || month == 6 || month == 9 || month == 11 {
        30
    } else {
        31
    }
}

/// The largest year either function reaches without overflow: `era * 146_097` stays in
/// `i64` for an era of at most 63 trillion.
pub open spec fn year_bound() -> int {
    25_000_000_000_000_000
}

/// The copy of `days_from_civil`. It does not overflow for any month 1 to 12, day 1 to 31
/// and year within `year_bound()`, and it equals `days_spec`.
fn days_from_civil(year: i64, month: i64, day: i64) -> (days: i64)
    requires
        1 <= month <= 12,
        1 <= day <= 31,
        -year_bound() <= year <= year_bound(),
    ensures
        days == days_spec(year as int, month as int, day as int),
{
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;

    era * 146_097 + day_of_era - 719_468
}

/// The copy of `civil_from_days`. It does not overflow for any `days` at most
/// `i64::MAX - 719_468`, and it equals `civil_spec`.
fn civil_from_days(days: i64) -> (date: (i64, i64, i64))
    requires
        days <= i64::MAX - 719_468,
    ensures
        (date.0 as int, date.1 as int, date.2 as int) == civil_spec(days as int),
{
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

/// `civil_from_days` gives a real date, and for at most 9 * 10^18 days either way a year that
/// `days_from_civil` takes without overflow. Near `i64::MAX` days the year is past
/// `year_bound()`, where `era * 146_097` no longer fits in `i64`.
proof fn civil_ranges(days: int)
    requires
        i64::MIN <= days <= i64::MAX - 719_468,
    ensures
        1 <= civil_spec(days).1 <= 12,
        1 <= civil_spec(days).2 <= days_in_month_spec(civil_spec(days).0, civil_spec(days).1),
        -9_000_000_000_000_000_000 <= days <= 9_000_000_000_000_000_000 ==> -year_bound()
            <= civil_spec(days).0 <= year_bound(),
{
}

/// Every day count that `civil_from_days` accepts comes back from `days_from_civil`.
proof fn days_round_trip(days: int)
    requires
        i64::MIN <= days <= i64::MAX - 719_468,
    ensures
        days_spec(civil_spec(days).0, civil_spec(days).1, civil_spec(days).2) == days,
{
}

} // verus!
