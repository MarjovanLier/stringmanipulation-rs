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
pub(crate) fn collapse_spaces(input: &[u8]) -> Cow<'_, [u8]> {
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
pub(crate) fn capitalise_prefixes(name: &mut [u8]) {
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
pub(crate) fn prefix_run(rest: &[u8]) -> Option<(Vec<usize>, usize)> {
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
pub(crate) fn is_letter(character: char) -> bool {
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
pub(crate) fn lowercase_particles(name: &mut [u8]) {
    for word in name.split_mut(|&byte| !(byte.is_ascii_alphanumeric() || byte == b'_')) {
        if PARTICLES.contains(&&*word)
            && let Some(first) = word.first_mut()
        {
            first.make_ascii_lowercase();
        }
    }
}

#[cfg(kani)]
mod proofs {
    use std::borrow::Cow;

    use super::{
        ByteMask, WORD_DELIMITERS, capitalise_words, collapse_spaces, prefix_run, str_replace, trim,
    };
    use crate::byte_set::ByteSet;
    use crate::tables::LETTERS;

    /// A symbolic byte string of at most `N` bytes.
    fn bytes<const N: usize>() -> ([u8; N], usize) {
        let buffer: [u8; N] = kani::any();
        let length: usize = kani::any();
        kani::assume(length <= N);
        (buffer, length)
    }

    /// Writes one proof per input length, each calling `$check::<...>()` with its own
    /// unwind bound. A fixed length keeps every slice, copy and `Vec` concrete in size: with
    /// a symbolic length, symbolic execution passed 1 GB on 5 bytes.
    macro_rules! per_length {
        ($check:ident: $($name:ident = [$($length:tt)*] unwind $unwind:literal;)+) => {
            $(
                #[doc = concat!("`", stringify!($check), "` for lengths ", stringify!($($length)*), ".")]
                #[kani::proof]
                #[kani::unwind($unwind)]
                #[kani::solver(kissat)]
                fn $name() {
                    $check::<$($length)*>();
                }
            )+
        };
    }

    /// PHP's `php_charmask()`, as its C loop reads a list, asked for one byte: is `probe` in
    /// the mask? Written with indexes, as in C, not with the slice patterns of `ByteMask::new`.
    fn php_charmask_contains(input: &[u8], probe: u8) -> bool {
        let end = input.len();
        let mut found = false;
        let mut at = 0;
        while at < end {
            let c = input[at];
            if at + 3 < end && input[at + 1] == b'.' && input[at + 2] == b'.' && input[at + 3] >= c
            {
                found |= c <= probe && probe <= input[at + 3];
                at += 3;
            } else if at + 1 < end && input[at] == b'.' && input[at + 1] == b'.' {
                // PHP warns about the malformed range and sets nothing for this byte.
            } else {
                found |= c == probe;
            }
            at += 1;
        }
        found
    }

    /// For every list of at most 5 bytes and every byte, `ByteMask::new` contains the byte
    /// exactly when PHP's `php_charmask()` sets it. Bound: lists of 5 bytes or fewer.
    #[kani::proof]
    #[kani::unwind(7)]
    fn byte_mask_matches_php_charmask() {
        let (buffer, length) = bytes::<5>();
        let list = &buffer[..length];
        let probe: u8 = kani::any();
        kani::cover!(length == 5 && list[1] == b'.' && list[2] == b'.', "a range");
        assert_eq!(
            ByteMask::new(list).contains(probe),
            php_charmask_contains(list, probe)
        );
    }

    /// For every mask and every string of at most 6 bytes, `trim` returns the slice from the
    /// first byte outside the mask to the last one, so its ends are outside the mask and it
    /// is the longest such slice. Bound: strings of 6 bytes or fewer; any mask.
    #[kani::proof]
    #[kani::unwind(8)]
    fn trim_keeps_the_maximal_unmasked_middle() {
        let mask = ByteMask(ByteSet::from_halves(kani::any(), kani::any()));
        let (buffer, length) = bytes::<6>();
        let input = &buffer[..length];
        let mut start = 0;
        while start < length && mask.contains(input[start]) {
            start += 1;
        }
        let mut end = length;
        while end > start && mask.contains(input[end - 1]) {
            end -= 1;
        }
        let result = trim(input, mask);
        kani::cover!(
            start > 0 && end < length && start < end,
            "both ends trimmed"
        );
        assert_eq!(result, &input[start..end]);
        assert_eq!(result.as_ptr(), input[start..].as_ptr());
    }

    /// For every string of at most 4 bytes, `collapse_spaces` equals the string with each
    /// run of spaces replaced by one space, and borrows exactly when no two spaces touch.
    /// Bound: strings of 4 bytes or fewer (6 bytes took the solver past 1 GB).
    #[kani::proof]
    #[kani::unwind(6)]
    #[kani::solver(kissat)]
    fn collapse_spaces_shortens_each_run() {
        let (buffer, length) = bytes::<4>();
        let input = &buffer[..length];
        let mut expected = [0_u8; 4];
        let mut written = 0;
        let mut pair = false;
        let mut at = 0;
        while at < length {
            expected[written] = input[at];
            written += 1;
            if input[at] == b' ' {
                let run = at;
                while at < length && input[at] == b' ' {
                    at += 1;
                }
                pair |= at - run >= 2;
            } else {
                at += 1;
            }
        }
        let result = collapse_spaces(input);
        kani::cover!(pair, "a run of spaces");
        assert_eq!(&*result, &expected[..written]);
        assert_eq!(matches!(result, Cow::Borrowed(_)), !pair);
    }

    /// `str_replace` with an `S`-byte search, an `R`-byte replacement and an `N`-byte
    /// subject, all bytes symbolic, equals a left-to-right scan by index and borrows exactly
    /// when the search is empty or absent.
    fn check_str_replace<const S: usize, const R: usize, const N: usize>() {
        let search: [u8; S] = kani::any();
        let replace: [u8; R] = kani::any();
        let subject: [u8; N] = kani::any();
        let mut expected = [0_u8; 16];
        let mut written = 0;
        let mut found = false;
        let mut at = 0;
        while at < N {
            let mut matches = S > 0 && at + S <= N;
            let mut offset = 0;
            while matches && offset < S {
                matches = subject[at + offset] == search[offset];
                offset += 1;
            }
            if matches {
                let mut copied = 0;
                while copied < R {
                    expected[written] = replace[copied];
                    written += 1;
                    copied += 1;
                }
                at += S;
                found = true;
            } else {
                expected[written] = subject[at];
                written += 1;
                at += 1;
            }
        }
        let result = str_replace(&search, &replace, &subject);
        // A search that is empty or longer than the subject can never be found; there the
        // interesting case is a subject that comes back unchanged.
        kani::cover!(
            if S == 0 || S > N {
                N > 0 && !found
            } else {
                found
            },
            "the search found, or a subject kept"
        );
        assert_eq!(result.len(), written);
        let mut index = 0;
        while index < written {
            assert_eq!(result[index], expected[index]);
            index += 1;
        }
        assert_eq!(matches!(result, Cow::Borrowed(_)), !found);
    }

    per_length! { check_str_replace:
        str_replace_empty_search = [0, 2, 3] unwind 6;
        str_replace_1_2_1 = [1, 2, 1] unwind 4;
        str_replace_1_2_2 = [1, 2, 2] unwind 5;
        // The output can be N * R bytes and the unwind must pass it. The cases [1, 2, 3],
        // [1, 2, 4], [1, 0, 4] and [2, 0, 4] took the solver past 1 GB.
        str_replace_1_1_4 = [1, 1, 4] unwind 6;
        str_replace_1_0_3 = [1, 0, 3] unwind 5;
        str_replace_2_1_1 = [2, 1, 1] unwind 4;
        str_replace_2_1_2 = [2, 1, 2] unwind 5;
        str_replace_2_1_3 = [2, 1, 3] unwind 6;
        str_replace_2_1_4 = [2, 1, 4] unwind 7;
        str_replace_2_0_3 = [2, 0, 3] unwind 5;
    }

    /// Which offsets after `from` end one or more of `[Mm]a?c` that start at `from`. A table
    /// filled over every parse, so it shares nothing with the greedy walk of `prefix_run`.
    /// Holds offsets up to 7, so `N` is 5 or less.
    fn unit_ends<const N: usize>(text: &[u8; N], from: usize) -> [bool; 8] {
        let mut reach = [false; 8];
        reach[from] = true;
        let mut at = from;
        while at < N {
            if reach[at] && (text[at] == b'M' || text[at] == b'm') {
                if at + 1 < N && text[at + 1] == b'c' {
                    reach[at + 2] = true;
                }
                if at + 2 < N && text[at + 1] == b'a' && text[at + 2] == b'c' {
                    reach[at + 3] = true;
                }
            }
            at += 1;
        }
        // `+` needs one prefix at least.
        reach[from] = false;
        reach
    }

    /// The end of the run `(?:[Mm]a?c)+(?! )` that PCRE takes at `from`: the furthest
    /// offset that ends a run and has no space after it, as backtracking gives back
    /// prefixes from the end.
    fn regex_run_end<const N: usize>(text: &[u8; N], from: usize) -> Option<usize> {
        let reach = unit_ends(text, from);
        let mut end = N;
        while end > from {
            if reach[end] && (end == N || text[end] != b' ') {
                return Some(end);
            }
            end -= 1;
        }
        None
    }

    /// `prefix_run` on `N` symbolic bytes ends where the regex's run ends, and gives the
    /// start of each prefix in that run.
    fn check_prefix_run<const N: usize>() {
        let text: [u8; N] = kani::any();
        let run = prefix_run(&text);
        // A prefix needs 2 bytes, so a shorter input can only have no run.
        kani::cover!(
            if N >= 2 { run.is_some() } else { run.is_none() },
            "a run, or none in fewer than 2 bytes"
        );
        assert_eq!(run.as_ref().map(|&(_, end)| end), regex_run_end(&text, 0));
        if let Some((starts, end)) = run {
            let mut unit = 0;
            for start in starts {
                assert_eq!(start, unit);
                unit += if text[unit + 1] == b'a' { 3 } else { 2 };
            }
            assert_eq!(unit, end);
        }
    }

    per_length! { check_prefix_run:
        prefix_run_0 = [0] unwind 3;
        prefix_run_1 = [1] unwind 4;
        prefix_run_2 = [2] unwind 5;
        prefix_run_3 = [3] unwind 6;
        // 5 bytes took the solver past 1 GB.
        prefix_run_4 = [4] unwind 7;
    }

    // No proof for `capitalise_prefixes`: its `str::from_utf8` alone took the solver to 633 MB
    // on an empty input, and 1 byte passed 1 GB, even with `is_letter` stubbed. The proof of
    // `prefix_run` covers the regex's run, and the fuzz target `name_fix` compares the whole
    // function with the same regex model on every input.

    /// `LETTERS` is sorted, each range has its low end at or below its high end, and a gap
    /// separates each range from the next: the binary search in `is_letter` needs that. The
    /// table is concrete, so this needs no symbolic input. A symbolic character against the
    /// table took the solver past 1 GB within 3 s, so the unit test
    /// `is_letter_matches_letters_for_every_character` checks all 1,114,112 code points
    /// instead.
    #[kani::proof]
    #[kani::unwind(700)]
    fn letters_are_sorted_disjoint_ranges() {
        let mut index = 0;
        while index < LETTERS.len() {
            let (low, high) = LETTERS[index];
            assert!(low <= high);
            if index + 1 < LETTERS.len() {
                assert!(high + 1 < LETTERS[index + 1].0);
            }
            index += 1;
        }
        kani::cover!(index == LETTERS.len(), "every range checked");
    }

    /// `capitalise_words` on `N` symbolic bytes upper-cases the first byte and each byte
    /// after a hyphen or a `ucwords()` delimiter, and nothing else.
    fn check_capitalise_words<const N: usize>() {
        let input: [u8; N] = kani::any();
        let mut name = input;
        capitalise_words(&mut name);
        let mut at = 0;
        while at < N {
            let starts =
                at == 0 || input[at - 1] == b'-' || WORD_DELIMITERS.contains(input[at - 1]);
            let expected = if starts {
                input[at].to_ascii_uppercase()
            } else {
                input[at]
            };
            kani::cover!(
                at > 0 && starts && input[at].is_ascii_lowercase(),
                "a later word"
            );
            assert_eq!(name[at], expected);
            at += 1;
        }
    }

    per_length! { check_capitalise_words:
        capitalise_words_6 = [6] unwind 8;
    }

    // No proof for `lowercase_particles`: the loop over the nine particles needs unwind 10,
    // and with it 2 symbolic bytes took the solver past 1 GB. The fuzz target `name_fix`
    // checks it with the same word-by-word model.
}

#[cfg(test)]
mod tests {
    use super::{ByteMask, is_letter, remove_accents, tables, trim};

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
    fn is_letter_matches_letters_for_every_character() {
        // One walk over the sorted ranges beside the code points, so every character is
        // checked against the table without a search.
        let mut ranges = tables::LETTERS.iter().peekable();
        for code in 0..=u32::from(char::MAX) {
            while ranges.next_if(|&&(_, high)| high < code).is_some() {}
            let expected = ranges.peek().is_some_and(|&&(low, _)| low <= code);
            if let Some(character) = char::from_u32(code) {
                assert_eq!(is_letter(character), expected, "U+{code:04X}");
            }
        }
    }

    #[test]
    fn strtr_never_rescans_replaced_output() {
        // "  " maps to " ": three spaces give two, as strtr() continues after the replaced pair.
        assert_eq!(&*remove_accents(b"a   b"), b"a  b");
    }
}
