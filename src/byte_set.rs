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

    /// This set plus every byte from `first` to `last`, both included.
    pub(crate) const fn with_range(mut self, first: u8, last: u8) -> Self {
        let mut byte = first;
        while byte < last {
            self = self.with(byte);
            byte += 1;
        }

        self.with(last)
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
    fn adding_a_byte_twice_keeps_it() {
        let set = ByteSet::of(b"aa\xFF\xFF").with(b'a').with(0xFF);
        assert!(set.contains(b'a'));
        assert!(set.contains(0xFF));
    }
}
