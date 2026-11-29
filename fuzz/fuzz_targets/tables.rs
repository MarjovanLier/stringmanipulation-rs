//! `remove_accents`, `utf8_ansi` and the `strtr()` tables behind them and `search_words`: no
//! panic, the `&str` and byte APIs agree, and each table's indexed `apply` gives what a plain
//! `strtr()` model gives.

#![no_main]

use libfuzzer_sys::fuzz_target;
use stringmanipulation::{bytes, fuzzing};

fuzz_target!(|data: &[u8]| {
    assert!(fuzzing::tables_match_strtr(data));
    let accents = bytes::remove_accents(data);
    let ansi = bytes::utf8_ansi(data);
    if let Ok(text) = str::from_utf8(data) {
        assert_eq!(stringmanipulation::remove_accents(text).as_bytes(), &*accents);
        assert_eq!(stringmanipulation::utf8_ansi(text).as_bytes(), &*ansi);
    }
});
