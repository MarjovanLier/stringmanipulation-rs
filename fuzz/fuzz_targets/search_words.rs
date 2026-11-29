//! `search_words`: no panic, the `&str` and byte APIs agree, the result has no run of spaces
//! and no padding, and `collapse_spaces` matches its model and borrows when nothing changes.

#![no_main]

use std::borrow::Cow;

use libfuzzer_sys::fuzz_target;
use stringmanipulation::{bytes, fuzzing};

fuzz_target!(|data: &[u8]| {
    let result = bytes::search_words(data);
    assert!(!result.windows(2).any(|pair| pair == b"  "), "a run of spaces");
    assert_eq!(bytes::trim(&result, bytes::ByteMask::DEFAULT), &*result, "padding");
    if let Ok(text) = str::from_utf8(data) {
        assert_eq!(stringmanipulation::search_words(text).as_bytes(), &*result);
    }

    let collapsed = fuzzing::collapse_spaces(data);
    assert_eq!(&*collapsed, stringmanipulation_fuzz::collapse_spaces(data).as_slice());
    let pair = data.windows(2).any(|pair| pair == b"  ");
    assert_eq!(matches!(collapsed, Cow::Borrowed(_)), !pair);
});
