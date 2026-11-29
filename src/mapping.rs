//! PHP's `strtr()` with an array: at each offset the longest key wins, and replaced output is
//! never scanned again.

use std::borrow::Cow;

/// One key and its replacement: the key's bytes packed big-endian into a `u64`.
pub(crate) type Entry = (u64, &'static [u8]);

/// The keys of one length, sorted by packed key.
pub(crate) type Group = (usize, &'static [Entry]);

/// A `strtr()` mapping, as `tools/generate.php` writes it into `tables.rs`.
#[derive(Debug)]
pub(crate) struct Mapping {
    /// For each first byte, one bit per length of the keys that start with it (bit 0 for
    /// length 1), so a byte that starts no key costs one load and a key needs one binary search
    /// per length it can have.
    pub(crate) lengths: [u8; 256],
    /// The keys by length, longest first.
    pub(crate) groups: &'static [Group],
}

impl Mapping {
    /// Applies the mapping to `input`, and borrows `input` when no key occurs in it.
    pub(crate) fn apply<'a>(&self, input: &'a [u8]) -> Cow<'a, [u8]> {
        let mut out: Option<Vec<u8>> = None;
        let mut rest = input;
        loop {
            let plain = rest
                .iter()
                .take_while(|&&byte| self.key_lengths(byte) == 0)
                .count();
            // `plain` counts bytes of `rest`, so both halves exist.
            let (unchanged, candidate) = rest.split_at(plain);
            if let Some(buffer) = out.as_mut() {
                buffer.extend_from_slice(unchanged);
            }

            let Some((&first, tail)) = candidate.split_first() else {
                break;
            };

            if let Some((replacement, after)) = self.longest_key(first, candidate) {
                let buffer = out.get_or_insert_with(|| {
                    // `candidate` is a suffix of `input`, so this is the input before it.
                    let (before, _) = input.split_at(input.len() - candidate.len());
                    let mut buffer = Vec::with_capacity(input.len() + 16);
                    buffer.extend_from_slice(before);
                    buffer
                });
                buffer.extend_from_slice(replacement);
                rest = after;
            } else {
                if let Some(buffer) = out.as_mut() {
                    buffer.push(first);
                }

                rest = tail;
            }
        }

        out.map_or(Cow::Borrowed(input), Cow::Owned)
    }

    /// The bits of the key lengths that start with `byte`.
    fn key_lengths(&self, byte: u8) -> u8 {
        self.lengths.get(usize::from(byte)).copied().unwrap_or(0)
    }

    /// True when a key of `length` bytes starts with `first`, so the lookup can skip the other
    /// lengths. Skipping is only a speed-up; the unit tests pin it.
    fn has_key(&self, first: u8, length: usize) -> bool {
        // A length above 8 has no bit; a plain shift that far panics.
        length
            .checked_sub(1)
            .and_then(|shift| u32::try_from(shift).ok())
            .and_then(|shift| self.key_lengths(first).checked_shr(shift))
            .is_some_and(|bits| bits & 1 == 1)
    }

    /// The replacement for the longest key at the start of `input`, whose first byte is
    /// `first`, and the input after the key.
    fn longest_key<'a>(&self, first: u8, input: &'a [u8]) -> Option<(&'static [u8], &'a [u8])> {
        self.groups
            .iter()
            .filter(|&&(length, _)| self.has_key(first, length))
            .find_map(|&(length, entries)| {
                let (key, after) = input.split_at_checked(length)?;
                // The shift leaves the low byte zero, so adding the next byte packs it.
                let packed = key
                    .iter()
                    .fold(0, |packed, &byte| (packed << 8) + u64::from(byte));
                let found = entries
                    .binary_search_by_key(&packed, |&(entry, _)| entry)
                    .ok()?;

                entries
                    .get(found)
                    .map(|&(_, replacement)| (replacement, after))
            })
    }
}

/// The bytes of a key packed by `tools/generate.php`: `length` bytes, big-endian.
#[cfg(any(test, kani, fuzzing))]
fn key_byte(packed: u64, length: usize, index: usize) -> u8 {
    let shift = 8 * (length - 1 - index);
    u8::try_from((packed >> shift) & 0xFF).unwrap_or(0)
}

/// `strtr()` as its PHP documentation states it, with no index and no packing: at each
/// offset, compare every key, take the longest that matches, and go on after it. Returns the
/// result and whether any key matched.
#[cfg(any(test, fuzzing))]
pub(crate) fn naive_apply(mapping: &Mapping, input: &[u8]) -> (Vec<u8>, bool) {
    let mut out = Vec::new();
    let mut matched = false;
    let mut rest = input;
    while let Some((&first, tail)) = rest.split_first() {
        // Every group is searched and the longest match taken, whatever order the groups have.
        let best = mapping
            .groups
            .iter()
            .filter_map(|&(length, entries)| {
                let key = rest.get(..length)?;
                entries
                    .iter()
                    .find(|&&(packed, _)| {
                        key.iter()
                            .enumerate()
                            .all(|(index, &byte)| byte == key_byte(packed, length, index))
                    })
                    .map(|&(_, replacement)| (length, replacement))
            })
            .max_by_key(|&(length, _)| length);
        if let Some((length, replacement)) = best {
            out.extend_from_slice(replacement);
            rest = rest.get(length..).unwrap_or_default();
            matched = true;
        } else {
            out.push(first);
            rest = tail;
        }
    }
    (out, matched)
}

/// True when `mapping` is the shape `apply` relies on: groups longest first, each holding
/// keys of its own length sorted strictly by packed key, and `lengths` holding exactly the
/// lengths of the keys that start with each byte.
#[cfg(test)]
fn well_formed(mapping: &Mapping) -> bool {
    let mut lengths = [0_u8; 256];
    let mut previous_length = usize::MAX;
    for &(length, entries) in mapping.groups {
        if length == 0 || length > 8 || length >= previous_length {
            return false;
        }
        previous_length = length;
        let mut previous_key = None;
        for &(packed, _) in entries {
            if previous_key.is_some_and(|key| key >= packed)
                || (length < 8 && packed >> (8 * length) != 0)
            {
                return false;
            }
            previous_key = Some(packed);
            lengths[usize::from(key_byte(packed, length, 0))] |= 1 << (length - 1);
        }
    }
    lengths == mapping.lengths
}

/// The length bits for `CASES`: keys start with `a` (lengths 1, 2 and 3) and `b` (1).
#[cfg(any(test, kani))]
const fn case_lengths() -> [u8; 256] {
    let mut lengths = [0; 256];
    lengths[0x61] = 0b111;
    lengths[0x62] = 0b001;
    lengths
}

/// A hand mapping with the cases `strtr()` must get right: keys that overlap at one offset
/// ("abb", "ab", "a"), a replacement that holds a key ("b" gives "ab"), and an empty
/// replacement ("abb" gives "").
#[cfg(any(test, kani))]
const CASES: Mapping = Mapping {
    lengths: case_lengths(),
    groups: &[
        (3, &[(0x0061_6262, b"")]),
        (2, &[(0x6162, b"X")]),
        (1, &[(0x61, b"Y"), (0x62, b"ab")]),
    ],
};

#[cfg(kani)]
mod proofs {
    use std::borrow::Cow;

    use super::{CASES, Mapping, key_byte};

    // No proof of `apply` as a whole: with `CASES`, one symbolic byte took the solver past
    // 1 GB once a match copies into the owned buffer, while `longest_key` alone (52 MB) and
    // `apply` without keys (255 MB) finish. The proofs below cover those two parts; the unit
    // tests compare `apply` with `naive_apply` on every input of 2 bytes or fewer for each
    // table, and on every string of up to 7 bytes from `abx` for `CASES`.

    /// `longest_key` on `N` symbolic bytes gives the replacement of the longest key of
    /// `CASES` at the start, and the input after that key, or nothing when none matches.
    fn check_longest_key<const N: usize>() {
        let input: [u8; N] = kani::any();
        let Some(&first) = input.first() else {
            return;
        };
        let mut best: Option<(usize, &[u8])> = None;
        for &(length, entries) in CASES.groups {
            for &(packed, replacement) in entries {
                let mut same = length <= N;
                let mut index = 0;
                while same && index < length {
                    same = input[index] == key_byte(packed, length, index);
                    index += 1;
                }
                if same && best.is_none_or(|(longest, _)| length > longest) {
                    best = Some((length, replacement));
                }
            }
        }
        let found = CASES.longest_key(first, &input);
        // The longest key is 3 bytes, so a shorter input reaches only a key of its own length.
        kani::cover!(
            best.is_some_and(|(length, _)| length == N.min(3)),
            "the longest key the input can hold"
        );
        assert_eq!(found.is_some(), best.is_some());
        if let (Some((replacement, after)), Some((length, expected))) = (found, best) {
            assert_eq!(replacement, expected);
            assert_eq!(after.len(), N - length);
        }
    }

    macro_rules! longest_key_proofs {
        ($($name:ident = $length:literal unwind $unwind:literal;)+) => {
            $(
                #[doc = concat!("`check_longest_key` for ", stringify!($length), " bytes.")]
                #[kani::proof]
                #[kani::unwind($unwind)]
                #[kani::solver(kissat)]
                fn $name() {
                    check_longest_key::<$length>();
                }
            )+
        };
    }

    longest_key_proofs! {
        longest_key_1 = 1 unwind 5;
        longest_key_2 = 2 unwind 5;
        longest_key_3 = 3 unwind 5;
        longest_key_4 = 4 unwind 6;
    }

    /// For every input of 4 bytes or fewer, `apply` with a mapping that has no keys borrows
    /// the input unchanged. Bound: 4 bytes.
    #[kani::proof]
    #[kani::unwind(6)]
    #[kani::solver(kissat)]
    fn apply_without_keys_borrows() {
        let buffer: [u8; 4] = kani::any();
        let length: usize = kani::any();
        kani::assume(length <= 4);
        let input = &buffer[..length];
        let mapping = Mapping {
            lengths: [0; 256],
            groups: &[],
        };
        let result = mapping.apply(input);
        kani::cover!(length == 4, "four bytes");
        assert!(
            matches!(result, Cow::Borrowed(borrowed) if borrowed.as_ptr() == input.as_ptr() && borrowed.len() == length)
        );
    }

    /// For every length table, first byte and length, `has_key` is true exactly when the
    /// length is 1 to 8 and its bit is set. No bound.
    #[kani::proof]
    fn has_key_reads_one_bit_per_length() {
        let mapping = Mapping {
            lengths: kani::any(),
            groups: &[],
        };
        let first: u8 = kani::any();
        let length: usize = kani::any();
        let bits = mapping.lengths[usize::from(first)];
        let expected = (1..=8).contains(&length) && (bits >> (length - 1)) & 1 == 1;
        kani::cover!(expected && length == 8, "the longest key length");
        assert_eq!(mapping.has_key(first, length), expected);
    }

    // The shape of the generated tables is concrete data, so the unit test
    // `every_table_matches_strtr_on_every_input_of_two_bytes_or_fewer` checks it with
    // `well_formed`; the same check as a proof took the solver past 1 GB.
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::{CASES, Mapping, naive_apply, well_formed};
    use crate::tables;

    #[test]
    fn apply_matches_strtr_on_every_short_string_of_the_case_bytes() {
        // `CASES` has keys made of `a` and `b`; `x` stands for a byte that starts no key.
        assert!(well_formed(&CASES));
        let mut inputs: Vec<Vec<u8>> = vec![Vec::new()];
        for _ in 0..7 {
            let longer: Vec<Vec<u8>> = inputs
                .iter()
                .filter(|input| input.len() == inputs.last().map_or(0, Vec::len))
                .flat_map(|input| {
                    b"abx"
                        .iter()
                        .map(move |&byte| [input.as_slice(), &[byte]].concat())
                })
                .collect();
            for input in &longer {
                let (expected, matched) = naive_apply(&CASES, input);
                let result = CASES.apply(input);
                assert_eq!(&*result, expected.as_slice(), "{input:?}");
                assert_eq!(matches!(result, Cow::Borrowed(_)), !matched, "{input:?}");
            }
            inputs.extend(longer);
        }
    }

    #[test]
    fn every_table_matches_strtr_on_every_input_of_two_bytes_or_fewer() {
        for table in [&tables::SEARCH_WORDS, &tables::ACCENTS, &tables::UTF8_ANSI] {
            assert!(well_formed(table));
            for high in 0..=u16::MAX {
                let pair = high.to_be_bytes();
                for input in [&pair[..1], &pair[..]] {
                    let (expected, _) = naive_apply(table, input);
                    assert_eq!(&*table.apply(input), expected.as_slice(), "{input:02X?}");
                }
            }
        }
    }

    /// The length bits for a mapping whose keys start with `a` (lengths 1 and 2) and `b` (1).
    const fn lengths() -> [u8; 256] {
        let mut lengths = [0; 256];
        // 0x61 is "a" and 0x62 is "b".
        lengths[0x61] = 0b11;
        lengths[0x62] = 0b01;
        lengths
    }

    /// "ab" and "a" both map, so "ab" wins at the first offset and "b" stays.
    const MAPPING: Mapping = Mapping {
        lengths: lengths(),
        groups: &[(2, &[(0x6162, b"X")]), (1, &[(0x61, b"Y"), (0x62, b"ab")])],
    };

    #[test]
    fn the_longest_key_wins() {
        assert_eq!(MAPPING.apply(b"aba"), Cow::<[u8]>::Owned(b"XY".to_vec()));
    }

    #[test]
    fn replaced_output_is_not_scanned_again() {
        // "b" becomes "ab", which would map again if strtr() rescanned its output.
        assert_eq!(MAPPING.apply(b"b"), Cow::<[u8]>::Owned(b"ab".to_vec()));
    }

    #[test]
    fn text_around_keys_is_kept() {
        assert_eq!(
            MAPPING.apply(b"xxaxx"),
            Cow::<[u8]>::Owned(b"xxYxx".to_vec())
        );
    }

    #[test]
    fn input_without_keys_stays_borrowed() {
        assert!(matches!(MAPPING.apply(b"xyz"), Cow::Borrowed(b"xyz")));
        assert!(matches!(MAPPING.apply(b""), Cow::Borrowed(b"")));
    }

    #[test]
    fn has_key_reads_one_bit_per_length() {
        assert!(MAPPING.has_key(b'a', 1));
        assert!(MAPPING.has_key(b'a', 2));
        assert!(MAPPING.has_key(b'b', 1));
        assert!(!MAPPING.has_key(b'b', 2));
        assert!(!MAPPING.has_key(b'a', 3));
        assert!(!MAPPING.has_key(b'x', 1));
        assert!(!MAPPING.has_key(b'a', 0));
        // Kani found that a length above 8 shifted the u8 bits too far and panicked.
        assert!(!MAPPING.has_key(b'a', 9));
        assert!(!MAPPING.has_key(b'a', usize::MAX));
    }
}
