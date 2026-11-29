//! `name_fix`: no panic, the `&str` and byte APIs agree, and its prefix and particle steps
//! match the regex models the Kani proofs use.

#![no_main]

use libfuzzer_sys::fuzz_target;
use stringmanipulation::{bytes, fuzzing};
use stringmanipulation_fuzz as model;

fuzz_target!(|data: &[u8]| {
    let fixed = bytes::name_fix(data);
    if let Ok(text) = str::from_utf8(data) {
        assert_eq!(stringmanipulation::name_fix(text).as_bytes(), fixed.as_slice());
    }

    let mut name = data.to_vec();
    fuzzing::capitalise_prefixes(&mut name);
    assert_eq!(name, model::capitalise_prefixes(data, fuzzing::is_letter));

    let mut name = data.to_vec();
    fuzzing::lowercase_particles(&mut name);
    assert_eq!(name, model::lowercase_particles(data));

    let run = fuzzing::prefix_run(data);
    assert_eq!(run.as_ref().map(|&(_, end)| end), model::regex_run_end(data, 0));
    if let Some((starts, end)) = run {
        let mut unit = 0;
        for start in starts {
            assert_eq!(start, unit);
            unit += if data[unit + 1] == b'a' { 3 } else { 2 };
        }
        assert_eq!(unit, end);
    }
});
