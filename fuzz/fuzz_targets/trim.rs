//! `trim` and `trim_chars`: no panic, the mask matches PHP's `php_charmask()` model, the
//! result is the longest middle slice whose ends are outside the mask, and the `&str` API
//! agrees with the byte API for an ASCII list.

#![no_main]

use libfuzzer_sys::fuzz_target;
use stringmanipulation::bytes::{self, ByteMask};
use stringmanipulation::{CharacterMask, trim_chars};
use stringmanipulation_fuzz::{php_charmask, split};

fuzz_target!(|data: &[u8]| {
    let parts = split(data, 2);
    let (list, subject) = (parts[0], parts[1]);
    let mask = php_charmask(list);
    let start = subject
        .iter()
        .position(|&byte| !mask[usize::from(byte)])
        .unwrap_or(subject.len());
    let end = subject
        .iter()
        .rposition(|&byte| !mask[usize::from(byte)])
        .map_or(start, |last| last + 1);
    let result = bytes::trim(subject, ByteMask::new(list));
    assert_eq!(result, &subject[start..end]);
    assert_eq!(result.as_ptr(), subject[start..].as_ptr());

    if let Ok(text) = str::from_utf8(subject) {
        let default = bytes::trim(subject, ByteMask::DEFAULT);
        assert_eq!(stringmanipulation::trim(text).as_bytes(), default);
        match str::from_utf8(list).map(CharacterMask::new) {
            Ok(Ok(characters)) => assert_eq!(trim_chars(text, characters).as_bytes(), result),
            Ok(Err(_)) => assert!(!list.is_ascii()),
            Err(_) => {}
        }
    }
});
