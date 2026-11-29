//! The private steps of the library, for the fuzz targets in `fuzz/`, which compare each one
//! with the model its Kani proof uses. Built only with `--cfg fuzzing`, which cargo-fuzz sets;
//! not part of the public API.

use std::borrow::Cow;

use crate::{bytes, mapping, tables};

/// `bytes::capitalise_prefixes`: the Mc and Mac step of `name_fix`.
pub fn capitalise_prefixes(name: &mut [u8]) {
    bytes::capitalise_prefixes(name);
}

/// `bytes::lowercase_particles`: the particle step of `name_fix`.
pub fn lowercase_particles(name: &mut [u8]) {
    bytes::lowercase_particles(name);
}

/// `bytes::prefix_run`: the run of prefixes at the start of `rest`.
#[must_use]
pub fn prefix_run(rest: &[u8]) -> Option<(Vec<usize>, usize)> {
    bytes::prefix_run(rest)
}

/// `bytes::collapse_spaces`: the run-of-spaces step of `search_words`.
#[must_use]
pub fn collapse_spaces(input: &[u8]) -> Cow<'_, [u8]> {
    bytes::collapse_spaces(input)
}

/// `bytes::is_letter`: Unicode general category L.
#[must_use]
pub fn is_letter(character: char) -> bool {
    bytes::is_letter(character)
}

/// True when each generated `strtr()` table's `apply` gives what `mapping::naive_apply`
/// gives for `input`, and borrows exactly when no key matches.
#[must_use]
pub fn tables_match_strtr(input: &[u8]) -> bool {
    [&tables::SEARCH_WORDS, &tables::ACCENTS, &tables::UTF8_ANSI]
        .iter()
        .all(|table| {
            let (expected, matched) = mapping::naive_apply(table, input);
            let result = table.apply(input);
            *result == *expected && matches!(result, Cow::Borrowed(_)) != matched
        })
}
