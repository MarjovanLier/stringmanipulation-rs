# stringmanipulation

A Rust port of the PHP library
[marjovanlier/stringmanipulation](https://github.com/MarjovanLier/StringManipulation):
search normalisation, accent removal, surname formatting and date validation, with the same
results as PHP, byte for byte.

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
  library to run it; CI runs it on PHP 8.4 and 8.5 with four seeds.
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
- **Fuzzing**: `fuzz/` holds cargo-fuzz targets, one per public function, outside the
  published crate. Each target checks that the function does not panic, that the `&str` and
  byte APIs agree, and that the result matches the reference models; a differential target
  replays its inputs against PHP. Fuzzing runs locally, not in CI.
- A proof counterexample or a fuzz finding that PHP can observe goes into the PHP library as
  a unit test and golden case, as a surviving mutant does.

## Tables

`src/tables.rs` is generated from the PHP library's mapping constants by `tools/generate.php`,
together with the code point ranges that PCRE2 matches with `\p{L}`, which `nameFix()` uses:

```sh
php tools/generate.php ../StringManipulation > src/tables.rs
```

## Licence

MIT or Apache 2.0, at your option.
