//! The byte API: every function takes and returns bytes, as PHP strings are bytes.
//!
//! Use it for input that may not be valid UTF-8. Its results match the PHP library byte for byte,
//! invalid UTF-8 included. For valid UTF-8, the functions at the crate root give the same results
//! as `&str` and [`String`].

use std::borrow::Cow;

use crate::byte_set::ByteSet;
use crate::date::{self, DateFormat};
use crate::tables;

/// The surname particles that [`name_fix`] writes in lowercase, as `nameFix()` capitalises them.
const PARTICLES: [&[u8]; 9] = [
    b"Van", b"Von", b"De", b"Den", b"Der", b"Des", b"Du", b"La", b"Le",
];

/// The delimiters after which PHP's `ucwords()` capitalises a letter.
const WORD_DELIMITERS: ByteSet = ByteSet::of(b" \t\r\n\x0C\x0B");

/// The bytes that [`trim`] strips, read from a PHP `trim()` character list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ByteMask(ByteSet);

impl ByteMask {
    /// PHP's `trim()` list before PHP 8.6 added the form feed: `" \t\n\r\0\x0B"`.
    pub const DEFAULT: Self = Self(ByteSet::of(b" \t\n\r\0\x0B"));

    /// Reads a PHP `trim()` character list, as PHP's `php_charmask()` does.
    ///
    /// `x..y` with `y` not below `x` is the range of bytes from `x` to `y`. A `..` that is not a
    /// range leaves out its first dot, as PHP does after its warning.
    ///
    /// ```
    /// use stringmanipulation::bytes::{ByteMask, trim};
    ///
    /// assert_eq!(trim(b"abcxcba", ByteMask::new(b"a..c")), b"x");
    /// ```
    #[must_use]
    pub const fn new(mut characters: &[u8]) -> Self {
        let mut set = ByteSet::EMPTY;
        while let [first, tail @ ..] = characters {
            if let [b'.', b'.', last, after @ ..] = tail
                && *last >= *first
            {
                set = set.with_range(*first, *last);
                characters = after;
                continue;
            }

            if !(*first == b'.' && matches!(tail, [b'.', ..])) {
                set = set.with(*first);
            }

            characters = tail;
        }

        Self(set)
    }

    /// True when `byte` is in the mask.
    pub(crate) const fn contains(self, byte: u8) -> bool {
        self.0.contains(byte)
    }
}

/// Normalises a string for database search, as `searchWords()` does.
///
/// Lowercases ASCII, removes accents, turns `* ? . , { } ( ) / \ @ : " _` into spaces, reduces
/// runs of spaces to one and trims the result.
///
/// ```
/// use stringmanipulation::bytes::search_words;
///
/// assert_eq!(&*search_words("Café Münchën".as_bytes()), b"cafe munchen");
/// ```
#[must_use]
pub fn search_words(words: &[u8]) -> Cow<'_, [u8]> {
    // Trimming first does not change the result, but it keeps a padded, normalised input borrowed.
    let mapped = tables::SEARCH_WORDS.apply(trim(words, ByteMask::DEFAULT));
    let collapsed = then(mapped, collapse_spaces);

    then(collapsed, |bytes| {
        Cow::Borrowed(trim(bytes, ByteMask::DEFAULT))
    })
}

/// Formats a surname, as `nameFix()` does.
///
/// Converts `\uXXXX` escapes and accents to ASCII, trims, reduces runs of spaces to one,
/// capitalises each word and each part of a hyphenated name, writes the particles van, von, de,
/// den, der, des, du, la and le in lowercase, and capitalises each mc or mac prefix that has no
/// letter before it and no space after it, together with the letter after it.
///
/// ```
/// use stringmanipulation::bytes::name_fix;
///
/// assert_eq!(name_fix(b"van der waals"), b"van der Waals");
/// assert_eq!(name_fix(b"1mcdonald"), b"1McDonald");
/// ```
#[must_use]
pub fn name_fix(last_name: &[u8]) -> Vec<u8> {
    let ansi = utf8_ansi(last_name);
    let accentless = remove_accents(trim(&ansi, ByteMask::DEFAULT));
    let mut name = collapse_spaces(&accentless).to_ascii_lowercase();

    capitalise_words(&mut name);
    lowercase_particles(&mut name);
    capitalise_prefixes(&mut name);

    name
}

/// Converts `\uXXXX` escapes of Latin-1 letters to the letters, as `utf8Ansi()` does.
///
/// ```
/// use stringmanipulation::bytes::utf8_ansi;
///
/// // The input is "Caf", a backslash and "u00e9".
/// let escaped = ["Caf", "u00e9"].join("\\");
/// assert_eq!(&*utf8_ansi(escaped.as_bytes()), "Café".as_bytes());
/// ```
#[must_use]
pub fn utf8_ansi(value: &[u8]) -> Cow<'_, [u8]> {
    tables::UTF8_ANSI.apply(value)
}

/// Removes accents and keeps the case, as `removeAccents()` does.
///
/// ```
/// use stringmanipulation::bytes::remove_accents;
///
/// assert_eq!(&*remove_accents("Ærøskøbing".as_bytes()), b"AEroskobing");
/// ```
#[must_use]
pub fn remove_accents(string: &[u8]) -> Cow<'_, [u8]> {
    tables::ACCENTS.apply(string)
}

/// Replaces every occurrence of `search` in `subject`, left to right, as `str_replace()` does.
///
/// An empty `search` changes nothing.
///
/// ```
/// use stringmanipulation::bytes::str_replace;
///
/// assert_eq!(&*str_replace(b"xx", b"yy", b"xxx"), b"yyx");
/// ```
#[must_use]
pub fn str_replace<'a>(search: &[u8], replace: &[u8], subject: &'a [u8]) -> Cow<'a, [u8]> {
    if search.is_empty() || !subject.windows(search.len()).any(|window| window == search) {
        return Cow::Borrowed(subject);
    }

    let mut out = Vec::with_capacity(subject.len());
    let mut rest = subject;
    while let Some((&first, tail)) = rest.split_first() {
        if let Some(after) = rest.strip_prefix(search) {
            out.extend_from_slice(replace);
            rest = after;
        } else {
            out.push(first);
            rest = tail;
        }
    }

    Cow::Owned(out)
}

/// Applies each `(search, replace)` pair in order, as `str_replace()` does with arrays.
///
/// A later pair sees the output of an earlier pair. PHP's array forms map to pairs: a missing
/// replacement is an empty string, and one replacement string serves every search value.
///
/// ```
/// use stringmanipulation::bytes::str_replace_pairs;
///
/// let pairs: [(&[u8], &[u8]); 2] = [(b"a", b"b"), (b"b", b"c")];
/// assert_eq!(&*str_replace_pairs(&pairs, b"ab"), b"cc");
/// ```
#[must_use]
pub fn str_replace_pairs<'a>(pairs: &[(&[u8], &[u8])], subject: &'a [u8]) -> Cow<'a, [u8]> {
    pairs
        .iter()
        .fold(Cow::Borrowed(subject), |text, &(search, replace)| {
            then(text, |bytes| str_replace(search, replace, bytes))
        })
}

/// Strips the bytes in `mask` from both ends, as `trim()` does.
///
/// ```
/// use stringmanipulation::bytes::{ByteMask, trim};
///
/// assert_eq!(trim(b" \thello\n", ByteMask::DEFAULT), b"hello");
/// ```
#[must_use]
pub const fn trim(mut string: &[u8], mask: ByteMask) -> &[u8] {
    while let [first, rest @ ..] = string
        && mask.contains(*first)
    {
        string = rest;
    }

    while let [rest @ .., last] = string
        && mask.contains(*last)
    {
        string = rest;
    }

    string
}

/// Checks that `date` is a real date and time written exactly in `format`, as `isValidDate()`
/// does, reading the date in UTC. See [`crate::is_valid_date`] for the NUL byte rule.
///
/// ```
/// use stringmanipulation::DateFormat;
/// use stringmanipulation::bytes::is_valid_date;
///
/// assert!(is_valid_date(b"2012-02-29 23:59:59", &DateFormat::DEFAULT));
/// assert!(!is_valid_date(b"2012-02-30 12:00:00", &DateFormat::DEFAULT));
/// ```
#[must_use]
pub fn is_valid_date(date: &[u8], format: &DateFormat) -> bool {
    date::is_valid(date, format, date::now())
}

/// Runs `step` on borrowed or owned bytes, and keeps the borrow when both stay borrowed.
fn then<'a>(
    bytes: Cow<'a, [u8]>,
    step: impl for<'b> Fn(&'b [u8]) -> Cow<'b, [u8]>,
) -> Cow<'a, [u8]> {
    match bytes {
        Cow::Borrowed(borrowed) => step(borrowed),
        Cow::Owned(owned) => Cow::Owned(step(&owned).into_owned()),
    }
}

/// Reduces each run of two or more spaces to one space, as `preg_replace('# {2,}#', ' ', ...)`.
fn collapse_spaces(input: &[u8]) -> Cow<'_, [u8]> {
    if !input.windows(2).any(|pair| pair == b"  ") {
        return Cow::Borrowed(input);
    }

    let mut out = Vec::with_capacity(input.len());
    for &byte in input {
        if byte != b' ' || out.last() != Some(&b' ') {
            out.push(byte);
        }
    }

    Cow::Owned(out)
}

/// Capitalises each run of Mc and Mac prefixes and the ASCII letter after the run, as the
/// pattern `#(?<!\p{L})((?:[Mm]a?c)+)(?! )([a-z]?)#u` in `nameFix()` does. Matching scans left to
/// right and resumes after each match. Invalid UTF-8 fails the /u pattern, so nothing changes.
fn capitalise_prefixes(name: &mut [u8]) {
    let Ok(text) = str::from_utf8(name) else {
        return;
    };

    // The regex resumes after each match, but no match can start inside one anyway: every byte
    // of a match, and the byte after it, follows a letter.
    let mut capitals = Vec::new();
    let mut before = None;
    for (at, character) in text.char_indices() {
        if !before.is_some_and(is_letter)
            && let Some((starts, end)) = text.as_bytes().get(at..).and_then(prefix_run)
        {
            capitals.extend(starts.iter().map(|start| at + start));
            if text
                .as_bytes()
                .get(at + end)
                .is_some_and(u8::is_ascii_lowercase)
            {
                capitals.push(at + end);
            }
        }

        before = Some(character);
    }

    for at in capitals {
        if let Some(byte) = name.get_mut(at) {
            byte.make_ascii_uppercase();
        }
    }
}

/// The run of prefixes `(?:[Mm]a?c)+(?! )` at the start of `rest`: where each prefix starts and
/// where the run ends. Like the regex, it gives back prefixes from the end until no space follows.
fn prefix_run(rest: &[u8]) -> Option<(Vec<usize>, usize)> {
    let mut prefixes: Vec<(usize, usize)> = Vec::new();
    let mut end = 0;
    while let Some(length) = match rest.get(end..) {
        Some([b'M' | b'm', b'a', b'c', ..]) => Some(3),
        Some([b'M' | b'm', b'c', ..]) => Some(2),
        _ => None,
    } {
        prefixes.push((end, end + length));
        end += length;
    }

    while let Some(&(_, run_end)) = prefixes.last() {
        if rest.get(run_end) != Some(&b' ') {
            return Some((prefixes.iter().map(|&(start, _)| start).collect(), run_end));
        }

        let _ = prefixes.pop();
    }

    None
}

/// True for a code point in Unicode general category L, from the PCRE2 table in [`tables::LETTERS`].
fn is_letter(character: char) -> bool {
    let code = u32::from(character);
    tables::LETTERS
        .binary_search_by(|&(low, high)| {
            if high < code {
                std::cmp::Ordering::Less
            } else if low > code {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// Uppercases the first byte, each byte after a hyphen and each byte after a `ucwords()`
/// delimiter, as `implode('-', array_map(ucwords(...), explode('-', ...)))` does. ASCII only,
/// as in PHP 8.
fn capitalise_words(name: &mut [u8]) {
    let mut capitalise = true;
    for byte in name {
        if capitalise {
            byte.make_ascii_uppercase();
        }

        capitalise = *byte == b'-' || WORD_DELIMITERS.contains(*byte);
    }
}

/// Lowercases the first letter of a particle that stands as a whole word, as the `\b` patterns in
/// `nameFix()` do. Without /u, a PCRE word character is ASCII `[A-Za-z0-9_]`.
fn lowercase_particles(name: &mut [u8]) {
    for word in name.split_mut(|&byte| !(byte.is_ascii_alphanumeric() || byte == b'_')) {
        if PARTICLES.contains(&&*word)
            && let Some(first) = word.first_mut()
        {
            first.make_ascii_lowercase();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ByteMask, is_letter, remove_accents, trim};

    #[test]
    fn byte_mask_reads_malformed_ranges_as_php_does() {
        assert_eq!(trim(b"..x..", ByteMask::new(b"..")), b"x");
        assert_eq!(trim(b"a.b", ByteMask::new(b"a..")), b"b");
        assert_eq!(trim(b"zxz", ByteMask::new(b"z..a")), b"x");
        assert_eq!(trim(b"bxb", ByteMask::new(b"a..c..e")), b"x");
    }

    #[test]
    fn is_letter_follows_general_category_l() {
        assert!(is_letter('α'));
        assert!(is_letter('a'));
        assert!(!is_letter('1'));
        // U+0345 is Alphabetic but a combining mark (Mn), so char::is_alphabetic() would differ.
        assert!(!is_letter('\u{0345}'));
    }

    #[test]
    fn strtr_never_rescans_replaced_output() {
        // "  " maps to " ": three spaces give two, as strtr() continues after the replaced pair.
        assert_eq!(&*remove_accents(b"a   b"), b"a  b");
    }
}
