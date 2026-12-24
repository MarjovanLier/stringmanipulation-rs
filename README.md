# stringmanipulation

A Rust port of the PHP library
[marjovanlier/stringmanipulation](https://github.com/MarjovanLier/StringManipulation):
search normalisation, accent removal, surname formatting and date validation, with the same
results as PHP, byte for byte. The version number equals the PHP release that the crate matches.

- No runtime dependencies and no `unsafe`.
- The library code cannot panic: Clippy denies `unwrap`, `expect`, `panic` and indexing.
- Two APIs: `&str` functions at the crate root, and the same functions for bytes in
  `stringmanipulation::bytes`, which also accept invalid UTF-8 as PHP does.
- Functions that often change nothing return `Cow` and borrow their input then.
- Tested against the PHP library with golden files, a differential test and mutation testing,
  and checked further with formal proofs (Kani and Verus) and fuzz tests (cargo-fuzz).

```rust
use stringmanipulation::{DateFormat, is_valid_date, name_fix, remove_accents, search_words};

assert_eq!(search_words("John_Doe@Example.com"), "john doe example com");
assert_eq!(name_fix("mcdonald-van der waals"), "McDonald-van der Waals");
assert_eq!(remove_accents("Crème Brûlée"), "Creme Brulee");
let format = DateFormat::new("d-m-Y").expect("a supported format");
assert!(is_valid_date("29-02-2024", &format));
assert!(!is_valid_date("29-02-2023", &format));
```

## Functions

| PHP | Rust | Returns |
|---|---|---|
| `searchWords()` | `search_words(&str)` | `Cow<str>` |
| `nameFix()` | `name_fix(&str)` | `String` |
| `removeAccents()` | `remove_accents(&str)` | `Cow<str>` |
| `utf8Ansi()` | `utf8_ansi(&str)` | `Cow<str>` |
| `strReplace()` with strings | `str_replace(&str, &str, &str)` | `Cow<str>` |
| `strReplace()` with arrays | `str_replace_pairs(&[(&str, &str)], &str)` | `Cow<str>` |
| `trim()` with the default list | `trim(&str)` | `&str` |
| `trim()` with a list | `trim_chars(&str, CharacterMask)` | `&str` |
| `isValidDate()` | `is_valid_date(&str, &DateFormat)` | `bool` |

## Where the Rust API differs from PHP

| PHP | Rust | Reason |
|---|---|---|
| `null` input | no `Option` parameter | Map an `Option` with the function. `utf8Ansi(null)` is `""` in PHP: use `value.map_or(Cow::Borrowed(""), utf8_ansi)`. |
| `isValidDate()` takes any format string | `DateFormat::new()` reads the numeric characters `d j m n Y y H G h g i s A a`, spaces, literals and `\` escapes, and returns `DateFormatError` for the others (`D M F l U T e` and more) | An unsupported character is an error you see, not a silent `false`. |
| `trim()` takes any bytes in its list | `CharacterMask::new()` accepts only ASCII and returns `NonAsciiCharacter` otherwise | PHP trims bytes, so a multi-byte character in the list can cut another character in half. `bytes::trim` with `bytes::ByteMask` keeps PHP's behaviour. |
| `strReplace(string, array, ...)` is a `TypeError` | not expressible | The pairs API has no such shape. |
| `isValidDate()` throws `ValueError` for a NUL byte in the date | `false` | A NUL byte cannot be part of a valid date. |

`is_valid_date` and PHP (from 3.0.3) both read dates in UTC, whatever PHP's default timezone
is. Fields that a date format leaves out come from the current time in UTC, so
`is_valid_date("31", &DateFormat::new("d")?)` depends on the current month, as in PHP.

## How the port is tested

```text
PHP unit tests ──record──> golden files ──replay──> PHP GoldenFileTest
                               │
                               └─────────replay──> Rust golden test (both APIs)

generated inputs ──> tools/oracle.php (PHP) ──┐
        └──────────> Rust (both APIs) ────────┴──> e2e_php_parity: every result equal
```

- **Golden**: `tests/golden/` is a copy of the PHP library's golden files. Each holds every
  library call that one PHP unit test class makes, with its arguments and result. The PHP suite
  and `src/golden.rs` replay the same files, so a new PHP test row is a new Rust test case. CI
  checks that the copy equals the files of the pinned PHP release.
- **End to end**: `tests/e2e_php_parity.rs` generates 24,000 calls per seed from fragments that
  reach every branch (prefixes, particles, accents, `\u` escapes, invalid UTF-8, date formats)
  and compares both Rust APIs with PHP. Set `STRINGMANIPULATION_PHP` to a checkout of the PHP
  library to run it; CI runs it on PHP 8.4, 8.5 and 8.6 with four seeds.
- **Feature**: `tests/feature_api.rs` covers the Rust contract: normal, rejected and edge input
  per function, error types and messages, borrowing, and the `&str` and byte APIs agreeing.
- **Unit**: each module tests its own parts, such as the strtr() matcher and the calendar maths.
- **Mutation**: CI runs `cargo mutants` and fails when a mutant survives. A case that a
  surviving mutant revealed goes into the PHP library as a unit test and golden case, so both
  ports check it.
- **Formal proofs**: Kani proofs sit in a `#[cfg(kani)] mod proofs` beside each module's tests.
  Each one checks a function against a plain reference model for every input up to a stated
  size, and that it cannot panic or overflow there. Verus proofs in `verus/` cover the calendar
  maths for every day count, as checked copies: `tests/verus_copies.rs` fails when a copy
  differs from `src/date.rs`. The proofs run locally with `scripts/prove.sh`, which caps solver
  memory and time and runs one proof at a time; they are not part of CI.
- **Fuzzing**: `fuzz/` holds seven cargo-fuzz targets, outside the published crate, that
  between them call every public function. Each target checks that nothing panics, that the
  `&str` and byte APIs agree, and that the results match the reference models; a differential
  target replays its inputs against PHP. Fuzzing runs locally, not in CI.
- A proof counterexample or a fuzz finding that PHP can observe goes into the PHP library as
  a unit test and golden case, as a surviving mutant does.

## Proof and fuzz results

Run on 29 and 30 November 2026 on an Apple Silicon Mac, with Kani 0.68.0 (CBMC 6.11.0), Verus
0.2026.11.22.1ce6a59 and cargo-fuzz 0.13.2. Each proof also failed when its function was
broken on purpose. Time and memory are per proof (the largest of a function's harnesses),
measured by `scripts/prove.sh` in one run of all 38 harnesses on the final code; every
`kani::cover!` was satisfied.

| Function | Proof | Bound | Time, solver peak |
|---|---|---|---|
| `ByteSet::with`, `with_range`, `contains` | Kani, against a `[bool; 256]` model | none | 2 s, 35 MB |
| `ByteMask::new` | Kani, against PHP's `php_charmask()` loop | lists of 5 bytes or fewer | 7 s, 177 MB |
| `bytes::trim` | Kani: the longest middle slice with both ends outside the mask | 6 bytes, any mask | 3 s, 280 MB |
| `collapse_spaces` | Kani, against a model; borrows when nothing changes | 4 bytes | 18 s, 587 MB |
| `bytes::str_replace` | Kani, against a scan by index; borrows when nothing is found | search 0 to 2 bytes, replacement 0 to 2, output 5 bytes or fewer | 78 s, 646 MB |
| `prefix_run` | Kani, against a table of every parse of `(?:[Mm]a?c)+(?! )` | 4 bytes | 33 s, 748 MB |
| `capitalise_words` | Kani, against a model | 6 bytes | 1 s, 29 MB |
| `is_letter` | Kani: `LETTERS` is sorted and disjoint; unit test: every code point | none | 6 s, 128 MB |
| `Mapping::has_key` | Kani | none | 1 s, 39 MB |
| `Mapping::longest_key` | Kani, against every key of a hand mapping | 4 bytes | 5 s, 103 MB |
| `Mapping::apply` without keys | Kani: borrows its input | 4 bytes | 11 s, 313 MB |
| `days_in_month`, `is_valid_time_part` | Kani, against `checkdate()` | year 0 to 32768, other fields any | 2 s, 38 MB |
| `number`, `two_digits` | Kani, against a digit loop | 5 bytes | 3 s, 75 MB |
| `normalise` | Kani: gives a real date and time for every field a date can give, and keeps a real time | year 0 to 9999, fields 0 to 99 | 18 s, 83 MB |
| `parse` | Kani: no panic, fields in range | one token, 4 bytes | 60 s, 733 MB |
| `is_valid` | Kani: no panic or overflow for any current time (`write` stubbed) | one token, 2 bytes | 83 s, 781 MB |
| `days_from_civil`, `civil_from_days` | Verus: no overflow, real dates, and every day count comes back | every `i64` day up to `i64::MAX - 719468` | 3 s, 37 MB |

Not proved, with the reason and what covers the function instead:

| Function | Why the proof could not finish | Covered by |
|---|---|---|
| `Mapping::apply` with keys | 1 symbolic byte passed 1 GB once a match copies into the owned buffer | unit tests: every input of 2 bytes or fewer for each table; every string of up to 7 bytes from `abx` for a hand mapping; fuzz target `tables` |
| `capitalise_prefixes` | `str::from_utf8` alone took 633 MB; 1 byte passed 1 GB | the `prefix_run` proof; fuzz target `name_fix` against the regex model |
| `lowercase_particles` | the loop over 9 particles needs unwind 10; 2 bytes passed 1 GB | fuzz target `name_fix` against a word model |
| `normalise` keeps every real date | a symbolic date passed 600 s; Verus did not finish the date round trip either | unit test: every date of years 1 to 32767 |
| `write` | `format!` of one minute, on any real date and time, passed 1 GB in 10 s | the golden replay of every `isValidDate` case; fuzz target `php_differential` |
| `&str` API equals the byte API | a symbolic string costs hundreds of MB; `str_replace` and `trim_chars` on 2 characters passed 1 GB | every fuzz target, on valid UTF-8; the golden replay of both APIs |

Fuzzing, each target for 600 s with `-rss_limit_mb=1024`, seeded from the golden files. The
`name_fix`, `tables` and `php_differential` runs below also used `-max_len=1024`:

| Target | Checks | Runs | Result |
|---|---|---|---|
| `search_words` | no run of spaces or padding; `collapse_spaces` against its model; both APIs | 112 million | clean |
| `name_fix` | prefix and particle steps against their models; both APIs | 23 million | clean (a first run without `-max_len` reached the memory limit after 179 s as the corpus grew; its saved input needs 41 MB alone) |
| `tables` | each table's `apply` against `strtr()`; `remove_accents` and `utf8_ansi` in both APIs | 2.4 million | clean |
| `str_replace` | `str_replace` and `str_replace_pairs` against a scan; borrowing; both APIs | 59 million | clean |
| `trim` | `ByteMask::new` against `php_charmask()`; the longest middle slice; both APIs | 239 million | clean |
| `is_valid_date` | no panic or overflow for any format and date; both APIs | 201 million | clean |
| `php_differential` | every function against the PHP library, on PHP 8.4, 8.5 and 8.6 | 8.0, 12.2 and 10.2 million | clean |

To repeat a run: `scripts/prove.sh kani --harness <name> --exact`, `scripts/prove.sh verus`, and
from `fuzz/`, `cargo run --example seed` once, then
`cargo +nightly fuzz run <target> -- -max_total_time=600 -rss_limit_mb=1024`. The differential
target needs `STRINGMANIPULATION_PHP` (a checkout of the PHP library) and, for a PHP version,
`STRINGMANIPULATION_PHP_BINARY`.

## Tables

`src/tables.rs` is generated from the PHP library's mapping constants by `tools/generate.php`,
together with the code point ranges that PCRE2 matches with `\p{L}`, which `nameFix()` uses:

```sh
php tools/generate.php ../StringManipulation > src/tables.rs
```

## Licence

MIT or Apache 2.0, at your option.
