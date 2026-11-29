//! `str_replace` and `str_replace_pairs`: no panic, the `&str` and byte APIs agree, the
//! result matches a scan by index, and it borrows exactly when nothing is replaced.

#![no_main]

use std::borrow::Cow;

use libfuzzer_sys::fuzz_target;
use stringmanipulation::bytes;
use stringmanipulation_fuzz::{split, str_replace};

fuzz_target!(|data: &[u8]| {
    let parts = split(data, 5);
    let (search, replace, subject) = (parts[0], parts[1], parts[4]);
    let result = bytes::str_replace(search, replace, subject);
    let (expected, found) = str_replace(search, replace, subject);
    assert_eq!(&*result, expected.as_slice());
    assert_eq!(matches!(result, Cow::Borrowed(_)), !found);

    let pairs: [(&[u8], &[u8]); 2] = [(parts[0], parts[1]), (parts[2], parts[3])];
    let (first, _) = str_replace(parts[0], parts[1], subject);
    let (second, _) = str_replace(parts[2], parts[3], &first);
    assert_eq!(&*bytes::str_replace_pairs(&pairs, subject), second.as_slice());

    let texts: Option<Vec<&str>> = parts.iter().map(|part| str::from_utf8(part).ok()).collect();
    if let Some(texts) = texts {
        let replaced = stringmanipulation::str_replace(texts[0], texts[1], texts[4]);
        assert_eq!(replaced.as_bytes(), expected.as_slice());
        let pairs = [(texts[0], texts[1]), (texts[2], texts[3])];
        let replaced = stringmanipulation::str_replace_pairs(&pairs, texts[4]);
        assert_eq!(replaced.as_bytes(), second.as_slice());
    }
});
