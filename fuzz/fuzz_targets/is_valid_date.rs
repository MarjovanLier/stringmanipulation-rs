//! `DateFormat::new` and `is_valid_date`: no panic or overflow for any format and date, the
//! `&str` and byte APIs agree, and a date with a NUL byte is never valid.

#![no_main]

use libfuzzer_sys::fuzz_target;
use stringmanipulation::{DateFormat, bytes};
use stringmanipulation_fuzz::split;

fuzz_target!(|data: &[u8]| {
    let parts = split(data, 2);
    let (format, date) = (parts[0], parts[1]);
    let Ok(format) = DateFormat::new(format) else {
        return;
    };
    let valid = bytes::is_valid_date(date, &format);
    assert!(!(valid && date.contains(&0)));
    if let Ok(text) = str::from_utf8(date) {
        // Both calls read the clock; only a change of date between them could differ, as
        // the time a format leaves out never shows in what it writes.
        assert_eq!(stringmanipulation::is_valid_date(text, &format), valid);
    }
});
