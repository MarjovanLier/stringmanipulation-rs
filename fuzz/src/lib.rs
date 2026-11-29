//! Reference models and input splitting for the fuzz targets.
//!
//! The models are the ones the Kani proofs in `src/` check the functions against, written
//! over slices instead of fixed-size arrays so they take any input.

/// Splits fuzz input into `count` byte strings: each string's length is the next byte,
/// modulo what is left, and the last string takes the rest.
#[must_use]
pub fn split(data: &[u8], count: usize) -> Vec<&[u8]> {
    let mut parts = Vec::with_capacity(count);
    let mut rest = data;
    for _ in 1..count {
        let Some((&length, tail)) = rest.split_first() else {
            parts.push(&rest[..0]);
            continue;
        };
        let length = usize::from(length).min(tail.len());
        let (part, after) = tail.split_at(length);
        parts.push(part);
        rest = after;
    }
    parts.push(rest);
    parts
}

/// `str_replace()` as a left-to-right scan by index, and whether the search was found.
#[must_use]
pub fn str_replace(search: &[u8], replace: &[u8], subject: &[u8]) -> (Vec<u8>, bool) {
    let mut out = Vec::new();
    let mut found = false;
    let mut at = 0;
    while at < subject.len() {
        if !search.is_empty() && subject[at..].starts_with(search) {
            out.extend_from_slice(replace);
            at += search.len();
            found = true;
        } else {
            out.push(subject[at]);
            at += 1;
        }
    }
    (out, found)
}

/// PHP's `php_charmask()` as its C loop reads a list: the set of bytes `trim()` strips.
#[must_use]
pub fn php_charmask(input: &[u8]) -> [bool; 256] {
    let mut mask = [false; 256];
    let end = input.len();
    let mut at = 0;
    while at < end {
        let c = input[at];
        if at + 3 < end && input[at + 1] == b'.' && input[at + 2] == b'.' && input[at + 3] >= c {
            for byte in c..=input[at + 3] {
                mask[usize::from(byte)] = true;
            }
            at += 3;
        } else if at + 1 < end && input[at] == b'.' && input[at + 1] == b'.' {
            // PHP warns about the malformed range and sets nothing for this byte.
        } else {
            mask[usize::from(c)] = true;
        }
        at += 1;
    }
    mask
}

/// Each run of spaces reduced to one space, as `preg_replace('# {2,}#', ' ', ...)` does.
#[must_use]
pub fn collapse_spaces(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for (index, &byte) in input.iter().enumerate() {
        if byte != b' ' || index == 0 || input[index - 1] != b' ' {
            out.push(byte);
        }
    }
    out
}

/// The end of the run `(?:[Mm]a?c)+(?! )` that PCRE takes at `from`: a table of the offsets
/// that end one or more prefixes, filled over every parse, then the furthest such offset with
/// no space after it.
#[must_use]
pub fn regex_run_end(text: &[u8], from: usize) -> Option<usize> {
    let mut reach = vec![false; text.len() + 4];
    reach[from] = true;
    for at in from..text.len() {
        if reach[at] && (text[at] == b'M' || text[at] == b'm') {
            if text.get(at + 1) == Some(&b'c') {
                reach[at + 2] = true;
            }
            if text.get(at + 1) == Some(&b'a') && text.get(at + 2) == Some(&b'c') {
                reach[at + 3] = true;
            }
        }
    }
    (from + 1..=text.len())
        .rev()
        .find(|&end| reach[end] && text.get(end) != Some(&b' '))
}

/// `nameFix()`'s pattern `#(?<!\p{L})((?:[Mm]a?c)+)(?! )([a-z]?)#u` as PCRE applies it:
/// at each character with no letter before it, take the run and the `[a-z]` after it,
/// upper-case each prefix's `m` and that letter, and go on after the match. Invalid UTF-8
/// fails the /u pattern, so nothing changes. `is_letter` is general category L.
#[must_use]
pub fn capitalise_prefixes(name: &[u8], is_letter: impl Fn(char) -> bool) -> Vec<u8> {
    let mut out = name.to_vec();
    let Ok(text) = str::from_utf8(name) else {
        return out;
    };
    let mut at = 0;
    while at < name.len() {
        let letter_before = text[..at].chars().next_back().is_some_and(&is_letter);
        if !letter_before && let Some(end) = regex_run_end(name, at) {
            let mut unit = at;
            while unit < end {
                out[unit] = out[unit].to_ascii_uppercase();
                unit += if name[unit + 1] == b'a' { 3 } else { 2 };
            }
            at = end;
            if name.get(at).is_some_and(u8::is_ascii_lowercase) {
                out[at] = out[at].to_ascii_uppercase();
                at += 1;
            }
        } else {
            at += text[at..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

/// The surname particles `nameFix()` writes in lowercase.
const PARTICLES: [&[u8]; 9] = [
    b"Van", b"Von", b"De", b"Den", b"Der", b"Des", b"Du", b"La", b"Le",
];

/// The first byte of each whole word that is a particle in lowercase, as the `\b` patterns in
/// `nameFix()` do without /u, where a word character is `[A-Za-z0-9_]`.
#[must_use]
pub fn lowercase_particles(name: &[u8]) -> Vec<u8> {
    let word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    let mut out = name.to_vec();
    let mut at = 0;
    while at < name.len() {
        if word(name[at]) && (at == 0 || !word(name[at - 1])) {
            let mut end = at;
            while end < name.len() && word(name[end]) {
                end += 1;
            }
            if PARTICLES.contains(&&name[at..end]) {
                out[at] = out[at].to_ascii_lowercase();
            }
            at = end;
        } else {
            at += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{capitalise_prefixes, collapse_spaces, split, str_replace};

    #[test]
    fn the_models_give_the_php_results() {
        let ascii = |character: char| character.is_ascii_alphabetic();
        assert_eq!(capitalise_prefixes(b"mcdonald macmac", ascii), b"McDonald MacMac");
        assert_eq!(capitalise_prefixes(b"zmcdonald", ascii), b"zmcdonald");
        assert_eq!(collapse_spaces(b"a   b  c"), b"a b c");
        assert_eq!(str_replace(b"xx", b"yy", b"xxx"), (b"yyx".to_vec(), true));
        assert_eq!(split(&[1, b'a', 2, b'b', b'c', b'd'], 3), [&b"a"[..], b"bc", b"d"]);
    }
}
