//! A set of bytes as two 128-bit halves: membership needs no table index, so it cannot panic.

/// A set of byte values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct ByteSet {
    /// Bytes 0 to 127, one bit each.
    low: u128,
    /// Bytes 128 to 255, one bit each.
    high: u128,
}

impl ByteSet {
    /// The set with no bytes.
    pub(crate) const EMPTY: Self = Self::from_halves(0, 0);

    /// The set whose bits are `low` for bytes 0 to 127 and `high` for bytes 128 to 255.
    pub(crate) const fn from_halves(low: u128, high: u128) -> Self {
        Self { low, high }
    }

    /// The set of the bytes in `bytes`.
    pub(crate) const fn of(mut bytes: &[u8]) -> Self {
        let mut set = Self::EMPTY;
        while let [first, rest @ ..] = bytes {
            set = set.with(*first);
            bytes = rest;
        }

        set
    }

    /// This set plus `byte`.
    pub(crate) const fn with(self, byte: u8) -> Self {
        if byte < 128 {
            Self {
                low: self.low | (1 << byte),
                ..self
            }
        } else {
            Self {
                high: self.high | (1 << (byte - 128)),
                ..self
            }
        }
    }

    /// This set plus every byte from `first` to `last`, both included; nothing when
    /// `first > last`.
    pub(crate) const fn with_range(self, first: u8, last: u8) -> Self {
        Self {
            low: self.low | half_range(first, last, 0),
            high: self.high | half_range(first, last, 128),
        }
    }

    /// True when `byte` is in this set.
    pub(crate) const fn contains(self, byte: u8) -> bool {
        if byte < 128 {
            (self.low >> byte) & 1 == 1
        } else {
            (self.high >> (byte - 128)) & 1 == 1
        }
    }
}

/// The bits of the bytes from `first` to `last` that fall in the half starting at `base`
/// (0 or 128), as a mask over that half. A closed form, not a loop, so a proof needs no
/// unwinding: a 257-step loop with symbolic bounds took the solver past 1 GB.
const fn half_range(first: u8, last: u8, base: u8) -> u128 {
    let top = base + 127;
    if first > last || last < base || first > top {
        return 0;
    }

    let low = first.saturating_sub(base);
    let high = 127 - top.saturating_sub(last);

    (u128::MAX >> (127 - (high - low))) << low
}

#[cfg(kani)]
mod proofs {
    use super::ByteSet;

    /// For every set given by its two halves and every byte, `with(added)` contains a byte
    /// exactly when the set did or the byte is `added`, and nothing else changes. No bound:
    /// both halves and both bytes are fully symbolic.
    #[kani::proof]
    fn with_adds_exactly_one_byte() {
        let set = ByteSet::from_halves(kani::any(), kani::any());
        let added: u8 = kani::any();
        let probe: u8 = kani::any();
        let after = set.with(added);
        kani::cover!(added >= 128 && probe == added, "a byte of the high half");
        assert_eq!(after.contains(probe), set.contains(probe) || probe == added);
    }

    /// For every set, every `first`, `last` and probe byte, `with_range(first, last)`
    /// adds exactly the bytes from `first` to `last`, and none when `first > last`. No
    /// bound.
    #[kani::proof]
    fn with_range_adds_exactly_the_range() {
        let set = ByteSet::from_halves(kani::any(), kani::any());
        let first: u8 = kani::any();
        let last: u8 = kani::any();
        let probe: u8 = kani::any();
        let after = set.with_range(first, last);
        kani::cover!(first < 128 && last >= 128, "a range across both halves");
        assert_eq!(
            after.contains(probe),
            set.contains(probe) || (first <= probe && probe <= last)
        );
    }

    /// `contains` agrees with a `[bool; 256]` model built by `with` for any two bytes.
    #[kani::proof]
    fn contains_matches_a_bool_model() {
        let one: u8 = kani::any();
        let two: u8 = kani::any();
        let mut model = [false; 256];
        model[usize::from(one)] = true;
        model[usize::from(two)] = true;
        let set = ByteSet::EMPTY.with(one).with(two);
        let probe: u8 = kani::any();
        kani::cover!(one == two, "the same byte twice");
        assert_eq!(set.contains(probe), model[usize::from(probe)]);
    }
}

#[cfg(test)]
mod tests {
    use super::ByteSet;

    #[test]
    fn holds_exactly_the_bytes_added() {
        let set = ByteSet::of(b"\0a\x7F").with(0x80).with_range(0xFE, 0xFF);
        let members: Vec<u8> = (0..=u8::MAX).filter(|&byte| set.contains(byte)).collect();
        assert_eq!(members, [0x00, b'a', 0x7F, 0x80, 0xFE, 0xFF]);
    }

    #[test]
    fn with_range_adds_every_byte_of_every_range() {
        for first in 0..=u8::MAX {
            for last in 0..=u8::MAX {
                let set = ByteSet::EMPTY.with_range(first, last);
                for probe in 0..=u8::MAX {
                    assert_eq!(
                        set.contains(probe),
                        first <= probe && probe <= last,
                        "{first}..{last} at {probe}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_range_keeps_the_bytes_already_in_the_set() {
        // ByteMask::new reads "ba..c" as `b` and then the range a to c, which holds `b` again.
        let set = ByteSet::of(b"b\x81")
            .with_range(b'a', b'c')
            .with_range(0x80, 0x82);
        let members: Vec<u8> = (0..=u8::MAX).filter(|&byte| set.contains(byte)).collect();
        assert_eq!(members, [b'a', b'b', b'c', 0x80, 0x81, 0x82]);
    }

    #[test]
    fn adding_a_byte_twice_keeps_it() {
        let set = ByteSet::of(b"aa\xFF\xFF").with(b'a').with(0xFF);
        assert!(set.contains(b'a'));
        assert!(set.contains(0xFF));
    }
}
