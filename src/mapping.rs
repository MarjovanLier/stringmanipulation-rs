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
        length
            .checked_sub(1)
            .is_some_and(|shift| (self.key_lengths(first) >> shift) & 1 == 1)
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

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::Mapping;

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
    }
}
