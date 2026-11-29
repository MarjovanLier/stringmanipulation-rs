//! Feature tests of the public API: what each function returns for normal, rejected and edge
//! input, and the Rust contract the golden files cannot express (types, errors, borrowing, and
//! the `&str` and byte APIs agreeing).

use std::borrow::Cow;
use std::error::Error;

use stringmanipulation::bytes::{self, ByteMask};
use stringmanipulation::{
    CharacterMask, DateFormat, DateFormatError, NonAsciiCharacter, is_valid_date, name_fix,
    remove_accents, search_words, str_replace, str_replace_pairs, trim, trim_chars, utf8_ansi,
};

/// Every public type can cross threads and lives without borrowing.
#[test]
fn public_types_are_send_sync_and_static() {
    const fn assert_traits<T: Send + Sync + 'static>() {}
    assert_traits::<DateFormat>();
    assert_traits::<DateFormatError>();
    assert_traits::<CharacterMask>();
    assert_traits::<NonAsciiCharacter>();
    assert_traits::<ByteMask>();
}

mod search_words {
    use super::{Cow, bytes, search_words};

    /// Lowercases, removes accents and turns punctuation into single spaces.
    #[test]
    fn normalises_for_search() {
        assert_eq!(search_words("John_Doe@Example.com"), "john doe example com");
        assert_eq!(search_words("  Crème   Brûlée  "), "creme brulee");
    }

    /// Text that is already normalised comes back borrowed, without an allocation.
    #[test]
    fn borrows_normalised_text() {
        assert!(matches!(
            search_words("already normal"),
            Cow::Borrowed("already normal")
        ));
        assert!(matches!(search_words("  padded "), Cow::Borrowed("padded")));
    }

    /// Empty and blank input give an empty string.
    #[test]
    fn empty_and_blank_input_give_empty_output() {
        assert_eq!(search_words(""), "");
        assert_eq!(search_words(" \t\n "), "");
    }

    /// The byte API keeps invalid UTF-8 and lowercases the ASCII around it.
    #[test]
    fn byte_api_keeps_invalid_utf8() {
        assert_eq!(&*bytes::search_words(b"Caf\xC3"), b"caf\xC3");
    }
}

mod name_fix {
    use super::{bytes, name_fix};

    /// Capitalises words and hyphenated parts, and fixes mc and mac prefixes.
    #[test]
    fn formats_surnames() {
        assert_eq!(name_fix("mcdonald"), "McDonald");
        assert_eq!(name_fix("macdonald-smith-jones"), "MacDonald-Smith-Jones");
        assert_eq!(name_fix("van der waals"), "van der Waals");
        assert_eq!(name_fix("de la tòrré"), "de la Torre");
    }

    /// A letter before the prefix blocks the prefix fix, as in PHP.
    #[test]
    fn letter_before_prefix_blocks_the_fix() {
        assert_eq!(name_fix("αmcdonald"), "αmcdonald");
        assert_eq!(name_fix("amcx"), "Amcx");
    }

    /// Empty and blank input give an empty string.
    #[test]
    fn empty_and_blank_input_give_empty_output() {
        assert_eq!(name_fix(""), "");
        assert_eq!(name_fix("   "), "");
    }

    /// Invalid UTF-8 skips the prefix fix but is otherwise handled byte by byte.
    #[test]
    fn byte_api_handles_invalid_utf8() {
        assert_eq!(bytes::name_fix(b"\xFFmcdonald"), b"\xFFmcdonald");
    }
}

mod remove_accents {
    use super::{Cow, bytes, remove_accents};

    /// Removes accents and keeps case.
    #[test]
    fn removes_accents_and_keeps_case() {
        assert_eq!(remove_accents("Ærøskøbing"), "AEroskobing");
        assert_eq!(remove_accents("ÁÉÍÓÚ áéíóú"), "AEIOU aeiou");
    }

    /// ASCII without mapped characters comes back borrowed.
    #[test]
    fn borrows_text_without_accents() {
        assert!(matches!(remove_accents("plain"), Cow::Borrowed("plain")));
        assert!(matches!(remove_accents(""), Cow::Borrowed("")));
    }

    /// A lone UTF-8 lead byte stays, as no key matches it.
    #[test]
    fn byte_api_keeps_lone_lead_bytes() {
        assert_eq!(&*bytes::remove_accents(b"\xC3\xA9\xC3"), b"e\xC3");
    }
}

mod utf8_ansi {
    use super::{Cow, utf8_ansi};

    /// Converts `\uXXXX` escapes of Latin-1 letters.
    #[test]
    fn converts_escapes() {
        let escaped = ["Caf", "u00e9 ", "u00c9t", "u00e9"].join("\\");
        assert_eq!(utf8_ansi(&escaped), "Café Été");
    }

    /// Unknown escapes and plain text stay unchanged and borrowed.
    #[test]
    fn leaves_other_text_borrowed() {
        let unknown = ["", "uZZZZ"].join("\\");
        assert!(matches!(utf8_ansi(&unknown), Cow::Borrowed(_)));
        assert!(matches!(utf8_ansi("plain"), Cow::Borrowed("plain")));
    }

    /// PHP's `utf8Ansi(null)` is `""`; in Rust the caller maps the `Option`.
    #[test]
    fn null_maps_to_empty_text() {
        let missing: Option<&str> = None;
        assert_eq!(missing.map_or(Cow::Borrowed(""), utf8_ansi), "");
    }
}

mod str_replace {
    use super::{Cow, bytes, str_replace, str_replace_pairs};

    /// Replaces every occurrence, left to right, without overlaps.
    #[test]
    fn replaces_every_occurrence() {
        assert_eq!(
            str_replace("apple", "banana", "I love apple."),
            "I love banana."
        );
        assert_eq!(str_replace("xx", "yy", "xxx"), "yyx");
    }

    /// An empty search or a missing match borrows the subject.
    #[test]
    fn borrows_when_nothing_changes() {
        assert!(matches!(str_replace("", "x", "abc"), Cow::Borrowed("abc")));
        assert!(matches!(str_replace("z", "x", "abc"), Cow::Borrowed("abc")));
    }

    /// Pairs apply in order, each to the output of the one before.
    #[test]
    fn pairs_apply_in_order() {
        assert_eq!(str_replace_pairs(&[("a", "b"), ("b", "c")], "ab"), "cc");
        assert_eq!(str_replace_pairs(&[], "ab"), "ab");
    }

    /// The byte API replaces invalid UTF-8 like any other bytes.
    #[test]
    fn byte_api_replaces_invalid_utf8() {
        assert_eq!(&*bytes::str_replace(b"\xFF", b"x", b"a\xFFb"), b"axb");
    }
}

mod trim {
    use super::{ByteMask, CharacterMask, Error, NonAsciiCharacter, bytes, trim, trim_chars};

    /// The default list strips space, tab, newline, return, NUL and vertical tab, not form feed.
    #[test]
    fn default_list_leaves_form_feed() {
        assert_eq!(trim(" \t\n\r\0\x0Bhello\x0B"), "hello");
        assert_eq!(trim("\x0Chello\x0C"), "\x0Chello\x0C");
    }

    /// A list with a range strips every character in it.
    #[test]
    fn ranges_strip_every_character_in_them() {
        let digits = CharacterMask::new("0..9").unwrap();
        assert_eq!(trim_chars("09x90", digits), "x");
        assert_eq!(trim_chars("", digits), "");
        assert_eq!(
            trim_chars("hello", CharacterMask::new("").unwrap()),
            "hello"
        );
    }

    /// A non-ASCII character in a list for `&str` is an error that names it.
    #[test]
    fn non_ascii_lists_are_rejected() {
        let error = CharacterMask::new("aé").unwrap_err();
        assert_eq!(error, NonAsciiCharacter { character: 'é' });
        assert_eq!(error.to_string(), "the trim character 'é' is not ASCII");
        assert!(error.source().is_none());
    }

    /// The byte API trims bytes and can cut a character in half, as PHP does.
    #[test]
    fn byte_api_trims_bytes() {
        let mask = ByteMask::new("é".as_bytes());
        assert_eq!(bytes::trim("x©".as_bytes(), mask), b"x\xC2");
        assert_eq!(
            bytes::trim(b"\xFFhello\xFF", ByteMask::new(b"\xFF")),
            b"hello"
        );
    }
}

mod is_valid_date {
    use super::{DateFormat, DateFormatError, Error, is_valid_date};

    /// Real dates in the format are valid.
    #[test]
    fn accepts_real_dates() {
        assert!(is_valid_date("2023-09-06 12:30:00", &DateFormat::DEFAULT));
        assert!(is_valid_date(
            "29-02-2024",
            &DateFormat::new("d-m-Y").unwrap()
        ));
        assert!(is_valid_date("1:00 PM", &DateFormat::new("g:i A").unwrap()));
    }

    /// Dates that do not exist, or do not match the format exactly, are invalid.
    #[test]
    fn rejects_impossible_or_mismatched_dates() {
        let format = DateFormat::new("d-m-Y").unwrap();
        assert!(!is_valid_date("29-02-2023", &format));
        assert!(!is_valid_date("31-04-2023", &format));
        assert!(!is_valid_date("2023-09-06", &format));
        assert!(!is_valid_date("6-9-2023", &format));
        assert!(!is_valid_date("", &format));
    }

    /// A NUL byte makes a date invalid, where PHP throws a `ValueError`; in the format it only
    /// fails to match, as in PHP.
    #[test]
    fn nul_bytes_are_invalid() {
        let year = DateFormat::new("Y").unwrap();
        assert!(!is_valid_date("2023\0", &year));
        assert!(!is_valid_date("2023\0", &DateFormat::new("Y\0").unwrap()));
        assert!(!is_valid_date("2023", &DateFormat::new("Y\0").unwrap()));
        assert!(is_valid_date("2023", &year));
    }

    /// Literal letters that are no PHP format character, and high bytes, match themselves.
    #[test]
    fn other_bytes_are_literals() {
        assert!(is_valid_date("2023Q", &DateFormat::new("YQ").unwrap()));
        assert!(super::bytes::is_valid_date(
            b"2023\xFF",
            &DateFormat::new(b"Y\xFF").unwrap()
        ));
    }

    /// Formats outside the numeric set are an error that names the character and its offset.
    #[test]
    fn rejects_unsupported_formats() {
        let error = DateFormat::new("d M Y").unwrap_err();
        assert_eq!(
            error,
            DateFormatError::Unsupported {
                character: b'M',
                offset: 2
            }
        );
        assert_eq!(
            error.to_string(),
            "the date format character 'M' at byte 2 is not supported"
        );
        assert!(error.source().is_none());
    }

    /// A trailing backslash is an error, and an escaped format character is a literal.
    #[test]
    fn handles_escapes() {
        assert_eq!(
            DateFormat::new("Y\\"),
            Err(DateFormatError::TrailingBackslash)
        );
        assert!(is_valid_date(
            "2023-09-06T12:30:00",
            &DateFormat::new("Y-m-d\\TH:i:s").unwrap()
        ));
        assert!(is_valid_date("2023M", &DateFormat::new("Y\\M").unwrap()));
    }

    /// The default format is PHP's `Y-m-d H:i:s`.
    #[test]
    fn default_format_is_php_default() {
        assert_eq!(DateFormat::new("Y-m-d H:i:s").unwrap(), DateFormat::DEFAULT);
    }
}

mod api_agreement {
    use super::{bytes, name_fix, remove_accents, search_words, utf8_ansi};

    /// Text with accents, mappings, prefixes and particles in many combinations.
    fn samples() -> Vec<String> {
        let parts = [
            "mc", "Mac", "van", "DER", "é", "Æ", "α", "-", " ", "  ", "_", "\u{2019}", "o'", "1",
        ];
        let mut samples = Vec::new();
        for first in parts {
            for second in parts {
                for third in parts {
                    samples.push(format!("{first}{second}{third}"));
                }
            }
        }

        samples
    }

    /// For valid UTF-8 the `&str` API and the byte API give the same bytes.
    #[test]
    fn text_and_byte_apis_agree() {
        for sample in samples() {
            let input = sample.as_bytes();
            assert_eq!(
                search_words(&sample).as_bytes(),
                &*bytes::search_words(input),
                "{sample:?}"
            );
            assert_eq!(
                name_fix(&sample).as_bytes(),
                bytes::name_fix(input),
                "{sample:?}"
            );
            assert_eq!(
                remove_accents(&sample).as_bytes(),
                &*bytes::remove_accents(input),
                "{sample:?}"
            );
            assert_eq!(
                utf8_ansi(&sample).as_bytes(),
                &*bytes::utf8_ansi(input),
                "{sample:?}"
            );
        }
    }

    /// The byte functions keep valid UTF-8 valid, which the `&str` API relies on.
    #[test]
    fn byte_api_keeps_utf8_valid() {
        for sample in samples() {
            let input = sample.as_bytes();
            assert!(
                str::from_utf8(&bytes::search_words(input)).is_ok(),
                "{sample:?}"
            );
            assert!(
                str::from_utf8(&bytes::name_fix(input)).is_ok(),
                "{sample:?}"
            );
            assert!(
                str::from_utf8(&bytes::remove_accents(input)).is_ok(),
                "{sample:?}"
            );
        }
    }

    /// Long input runs in one pass without a stack or size limit.
    #[test]
    fn long_input_is_handled() {
        let long = "Crème Brûlée mcdonald-van der waals ".repeat(30_000);
        assert_eq!(
            search_words(&long).len(),
            "creme brulee mcdonald-van der waals "
                .repeat(30_000)
                .trim_end()
                .len()
        );
        assert!(name_fix(&long).starts_with("Creme Brulee McDonald-van der Waals"));
    }
}
