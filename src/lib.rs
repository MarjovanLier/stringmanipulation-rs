//! String normalisation for search, accent removal, surname formatting and date validation, with
//! the same results as the PHP library
//! [`marjovanlier/stringmanipulation`](https://github.com/MarjovanLier/StringManipulation).
//!
//! The functions at the crate root take and return `&str`. The [`bytes`] module has the same
//! functions for bytes, which also accept invalid UTF-8 and give PHP's result for it byte for
//! byte. Every call in the PHP library's golden files replays against both. Formal proofs (Kani
//! and Verus) and fuzz tests check the functions beyond those cases; the README lists them.
//!
//! ```
//! use stringmanipulation::{name_fix, remove_accents, search_words};
//!
//! assert_eq!(search_words("John_Doe@Example.com"), "john doe example com");
//! assert_eq!(name_fix("macdonald-smith"), "MacDonald-Smith");
//! assert_eq!(remove_accents("Ærøskøbing"), "AEroskobing");
//! ```
//!
//! PHP's `null` inputs have no counterpart: map an `Option` with these functions instead. Where
//! PHP's `utf8Ansi(null)` gives `""`, use `value.map_or(Cow::Borrowed(""), utf8_ansi)`.

mod byte_set;
pub mod bytes;
mod date;
#[cfg(fuzzing)]
#[doc(hidden)]
pub mod fuzzing;
#[cfg(test)]
mod golden;
mod mapping;
#[rustfmt::skip]
mod tables;

use std::borrow::Cow;
use std::fmt;

use crate::bytes::ByteMask;
pub use crate::date::{DateFormat, DateFormatError};

/// The ASCII characters [`trim_chars`] strips, read from a PHP `trim()` character list.
///
/// A list for `&str` holds only ASCII, so trimming never cuts a character in half. For any other
/// byte, use [`bytes::ByteMask`] and [`bytes::trim`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CharacterMask(ByteMask);

/// Why [`CharacterMask::new`] rejects a character list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NonAsciiCharacter {
    /// The character that is not ASCII.
    pub character: char,
}

impl fmt::Display for NonAsciiCharacter {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "the trim character {:?} is not ASCII",
            self.character
        )
    }
}

impl std::error::Error for NonAsciiCharacter {}

impl CharacterMask {
    /// PHP's `trim()` list before PHP 8.6 added the form feed: `" \t\n\r\0\x0B"`.
    pub const DEFAULT: Self = Self(ByteMask::DEFAULT);

    /// Reads a PHP `trim()` character list, with `x..y` as the range from `x` to `y`.
    ///
    /// # Errors
    ///
    /// [`NonAsciiCharacter`] for the first character in `characters` that is not ASCII.
    ///
    /// ```
    /// use stringmanipulation::{CharacterMask, trim_chars};
    ///
    /// let digits = CharacterMask::new("0..9")?;
    /// assert_eq!(trim_chars("09x90", digits), "x");
    /// # Ok::<(), stringmanipulation::NonAsciiCharacter>(())
    /// ```
    pub fn new(characters: &str) -> Result<Self, NonAsciiCharacter> {
        characters
            .chars()
            .find(|character| !character.is_ascii())
            .map_or_else(
                || Ok(Self(ByteMask::new(characters.as_bytes()))),
                |character| Err(NonAsciiCharacter { character }),
            )
    }
}

/// Normalises a string for database search, as `searchWords()` does.
///
/// Lowercases ASCII, removes accents, turns `* ? . , { } ( ) / \ @ : " _` into spaces, reduces
/// runs of spaces to one and trims the result.
///
/// ```
/// use stringmanipulation::search_words;
///
/// assert_eq!(search_words("Café Münchën"), "cafe munchen");
/// ```
#[must_use]
pub fn search_words(words: &str) -> Cow<'_, str> {
    text(bytes::search_words(words.as_bytes()))
}

/// Formats a surname, as `nameFix()` does.
///
/// Converts `\uXXXX` escapes and accents to ASCII, trims, reduces runs of spaces to one,
/// capitalises each word and each part of a hyphenated name, writes the particles van, von, de,
/// den, der, des, du, la and le in lowercase, and capitalises each mc or mac prefix that has no
/// letter before it and no space after it, together with the letter after it.
///
/// ```
/// use stringmanipulation::name_fix;
///
/// assert_eq!(name_fix("mcdonald"), "McDonald");
/// assert_eq!(name_fix("1mcdonald"), "1McDonald");
/// assert_eq!(name_fix("VAN LIER"), "van Lier");
/// ```
#[must_use]
pub fn name_fix(last_name: &str) -> String {
    text(Cow::Owned(bytes::name_fix(last_name.as_bytes()))).into_owned()
}

/// Converts `\uXXXX` escapes of Latin-1 letters to the letters, as `utf8Ansi()` does.
///
/// ```
/// use stringmanipulation::utf8_ansi;
///
/// // The input is "Caf", a backslash and "u00e9".
/// let escaped = ["Caf", "u00e9"].join("\\");
/// assert_eq!(utf8_ansi(&escaped), "Café");
/// ```
#[must_use]
pub fn utf8_ansi(value: &str) -> Cow<'_, str> {
    text(bytes::utf8_ansi(value.as_bytes()))
}

/// Removes accents and keeps the case, as `removeAccents()` does.
///
/// ```
/// use stringmanipulation::remove_accents;
///
/// assert_eq!(remove_accents("Crème Brûlée"), "Creme Brulee");
/// ```
#[must_use]
pub fn remove_accents(string: &str) -> Cow<'_, str> {
    text(bytes::remove_accents(string.as_bytes()))
}

/// Replaces every occurrence of `search` in `subject`, left to right, as `str_replace()` does.
///
/// An empty `search` changes nothing.
///
/// ```
/// use stringmanipulation::str_replace;
///
/// assert_eq!(str_replace("apple", "banana", "I love apple."), "I love banana.");
/// ```
#[must_use]
pub fn str_replace<'a>(search: &str, replace: &str, subject: &'a str) -> Cow<'a, str> {
    text(bytes::str_replace(
        search.as_bytes(),
        replace.as_bytes(),
        subject.as_bytes(),
    ))
}

/// Applies each `(search, replace)` pair in order, as `str_replace()` does with arrays.
///
/// A later pair sees the output of an earlier pair. PHP's array forms map to pairs: a missing
/// replacement is an empty string, and one replacement string serves every search value.
///
/// ```
/// use stringmanipulation::str_replace_pairs;
///
/// assert_eq!(str_replace_pairs(&[("H", "h"), ("W", "w")], "Hello World"), "hello world");
/// ```
#[must_use]
pub fn str_replace_pairs<'a>(pairs: &[(&str, &str)], subject: &'a str) -> Cow<'a, str> {
    let pairs: Vec<(&[u8], &[u8])> = pairs
        .iter()
        .map(|&(search, replace)| (search.as_bytes(), replace.as_bytes()))
        .collect();

    text(bytes::str_replace_pairs(&pairs, subject.as_bytes()))
}

/// Strips `" \t\n\r\0\x0B"` from both ends, as `trim()` does with its default list before PHP 8.6.
///
/// ```
/// use stringmanipulation::trim;
///
/// assert_eq!(trim(" \thello\n"), "hello");
/// assert_eq!(trim("\x0Chello"), "\x0Chello");
/// ```
#[must_use]
pub fn trim(string: &str) -> &str {
    trim_chars(string, CharacterMask::DEFAULT)
}

/// Strips the characters in `mask` from both ends, as `trim()` does.
///
/// ```
/// use stringmanipulation::{CharacterMask, trim_chars};
///
/// assert_eq!(trim_chars("[hello]", CharacterMask::new("[]")?), "hello");
/// # Ok::<(), stringmanipulation::NonAsciiCharacter>(())
/// ```
#[must_use]
pub fn trim_chars(string: &str, mask: CharacterMask) -> &str {
    string.trim_matches(|character| u8::try_from(character).is_ok_and(|byte| mask.0.contains(byte)))
}

/// Checks that `date` is a real date and time written exactly in `format`, as `isValidDate()`
/// does.
///
/// Both this crate and PHP (from version 3.0.3) read the date in UTC, whatever PHP's default
/// timezone is, so a time that a daylight saving change skips elsewhere is valid.
///
/// The fields that `format` leaves out come from the current time in UTC, so
/// `is_valid_date("31", &DateFormat::new("d")?)` depends on the current month, as in PHP.
///
/// A date with a NUL byte is invalid. PHP throws a `ValueError` for it instead.
///
/// ```
/// use stringmanipulation::{DateFormat, is_valid_date};
///
/// assert!(is_valid_date("2023-09-06 12:30:00", &DateFormat::DEFAULT));
/// assert!(is_valid_date("29-02-2012", &DateFormat::new("d-m-Y")?));
/// assert!(!is_valid_date("31-04-2023", &DateFormat::new("d-m-Y")?));
/// # Ok::<(), stringmanipulation::DateFormatError>(())
/// ```
#[must_use]
pub fn is_valid_date(date: &str, format: &DateFormat) -> bool {
    bytes::is_valid_date(date.as_bytes(), format)
}

// No Kani proof that the `&str` functions equal the byte API: a symbolic string costs the
// solver hundreds of MB through `str::from_utf8` or `String::push`, and `str_replace` with a
// 1-character search and a 2-character subject, or `trim_chars` on 2 characters, passed 1 GB.
// The fuzz targets compare the two APIs on every valid UTF-8 input they reach, and the golden
// replay compares them on every PHP case.

/// Turns the result of a byte function back into text.
///
/// The byte functions keep valid UTF-8 valid: every mapping key and value is whole UTF-8, a key
/// starts with a lead byte so it never matches inside a character, and the other steps add or
/// remove only ASCII next to ASCII. The lossy conversion keeps this function total without a
/// panic; the golden replay checks that it never replaces a byte.
fn text(bytes: Cow<'_, [u8]>) -> Cow<'_, str> {
    match bytes {
        Cow::Borrowed(borrowed) => String::from_utf8_lossy(borrowed),
        Cow::Owned(owned) => Cow::Owned(
            String::from_utf8(owned)
                .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned()),
        ),
    }
}
