//! End to end: generated inputs go to the PHP library through `tools/oracle.php`, and both Rust
//! APIs must give PHP's result for every one.
//!
//! The test needs PHP and a checkout of the PHP library. Set `STRINGMANIPULATION_PHP` to the
//! checkout; without it the test reports that it did not run and passes. CI sets it.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use stringmanipulation::bytes::{self, ByteMask};
use stringmanipulation::{CharacterMask, DateFormat};

/// Calls per function.
const CALLS: usize = 3000;

/// Fragments that reach every branch: prefixes, particles, delimiters, accents, mappings, `\u`
/// escapes, letters outside the mappings, and bytes that are not valid UTF-8.
const FRAGMENTS: &[&[u8]] = &[
    b"mc",
    b"mac",
    b"Mc",
    b"MAC",
    b"van",
    b"VAN",
    b"Von",
    b"der",
    b"de",
    b"la",
    b"Le",
    b"du",
    b"des",
    b"-",
    b" ",
    b"  ",
    b"\t",
    b"\n",
    b"\0",
    b"\x0B",
    b"\x0C",
    b"_",
    b"@",
    b".",
    b",",
    b"(",
    b"/",
    b"\\",
    b"\"",
    b"'",
    b"a",
    b"Z",
    b"o",
    b"1",
    b"donald",
    b"Smith",
    "é".as_bytes(),
    "É".as_bytes(),
    "ß".as_bytes(),
    "Æ".as_bytes(),
    "ø".as_bytes(),
    "\u{2019}".as_bytes(),
    "\u{201C}".as_bytes(),
    "\u{201D}".as_bytes(),
    "α".as_bytes(),
    "Ω".as_bytes(),
    "ά".as_bytes(),
    "\u{0345}".as_bytes(),
    b"\\u00e9",
    b"\\u00C9",
    b"\\u00df",
    b"\xFF",
    b"\xC3",
    b"\xA9",
    b"\xE2\x80",
];

/// Format characters and separators for the date cases.
const DATE_TOKENS: &[u8] = b"djmnYyHGhgisAa-:/. ,TQ\xFF\0";

/// A small deterministic generator (`SplitMix64`), so a failure repeats.
struct Random(u64);

impl Random {
    /// The next 64 random bits.
    const fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    /// A number below `bound`.
    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(bound).unwrap()).unwrap()
    }

    /// One of `items`.
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    /// Up to `most` fragments joined.
    fn text(&mut self, most: usize) -> Vec<u8> {
        (0..self.below(most + 1))
            .flat_map(|_| self.pick(FRAGMENTS).to_vec())
            .collect()
    }

    /// Digits for a field, with a chance of the wrong width.
    fn digits(&mut self, width: usize, below: usize) -> Vec<u8> {
        let value = self.below(below);
        let text = if self.below(8) == 0 {
            value.to_string()
        } else {
            format!("{value:0width$}")
        };
        text.into_bytes()
    }

    /// A date format whose result does not depend on the current date: it names a year, a
    /// month and a day, or no date field at all.
    fn date_format(&mut self) -> Vec<u8> {
        loop {
            let format: Vec<u8> = (0..self.below(9))
                .map(|_| *self.pick(DATE_TOKENS))
                .collect();
            let has = |set: &[u8]| format.iter().any(|byte| set.contains(byte));
            let date_fields = [has(b"Yy"), has(b"mn"), has(b"dj")];
            if date_fields.iter().all(|&field| field) || date_fields.iter().all(|&field| !field) {
                return format;
            }
        }
    }

    /// A date written for `format`, valid or not.
    fn date(&mut self, format: &[u8]) -> Vec<u8> {
        let mut date = Vec::new();
        for &token in format {
            let part = match token {
                b'd' | b'm' | b'H' | b'h' | b'i' | b's' | b'y' => self.digits(2, 62),
                b'j' | b'n' | b'G' | b'g' => self.below(32).to_string().into_bytes(),
                b'Y' => self.digits(4, 3000),
                b'A' | b'a' => self
                    .pick(&[&b"AM"[..], b"PM", b"am", b"pm", b"XM"])
                    .to_vec(),
                // The escaped T in a format is two bytes in the format and one in the date.
                other => vec![other],
            };
            date.extend(part);
        }

        if self.below(10) == 0 {
            date.push(*self.pick(b" 0x\0\xFF"));
        }

        date
    }
}

/// A string argument for the oracle, as hex.
fn hex(bytes: &[u8]) -> Value {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    Value::String(
        bytes
            .iter()
            .flat_map(|&byte| {
                [
                    DIGITS[usize::from(byte >> 4)],
                    DIGITS[usize::from(byte & 15)],
                ]
            })
            .map(char::from)
            .collect(),
    )
}

/// One call: what goes to PHP, and what the byte and `&str` APIs answered.
struct Case {
    /// The call as the oracle reads it.
    call: Value,
    /// The byte API's answer, in the oracle's encoding.
    bytes: Value,
    /// The `&str` API's answer, when every input is valid UTF-8.
    text: Option<Value>,
}

/// True when every input is valid UTF-8.
fn all_text(inputs: &[&[u8]]) -> bool {
    inputs.iter().all(|input| str::from_utf8(input).is_ok())
}

/// The cases for every function, from `STRINGMANIPULATION_SEED` when it is set.
fn cases() -> Vec<Case> {
    let seed = std::env::var("STRINGMANIPULATION_SEED")
        .ok()
        .and_then(|seed| seed.parse().ok())
        .unwrap_or(0x5EED);
    let mut random = Random(seed);
    let mut cases = Vec::new();
    for _ in 0..CALLS {
        let input = random.text(8);
        text_cases(&input, &mut random, &mut cases);
        replace_cases(&input, &mut random, &mut cases);
        cases.push(date_case(&mut random));
    }

    cases
}

/// The `searchWords()`, `nameFix()`, `removeAccents()`, `utf8Ansi()` and `trim()` cases for `input`.
fn text_cases(input: &[u8], random: &mut Random, cases: &mut Vec<Case>) {
    let text = str::from_utf8(input).ok();
    {
        cases.push(Case {
            call: json!({"method": "searchWords", "arguments": [hex(input)]}),
            bytes: hex(&bytes::search_words(input)),
            text: text.map(|value| hex(stringmanipulation::search_words(value).as_bytes())),
        });
        cases.push(Case {
            call: json!({"method": "nameFix", "arguments": [hex(input)]}),
            bytes: hex(&bytes::name_fix(input)),
            text: text.map(|value| hex(stringmanipulation::name_fix(value).as_bytes())),
        });
        cases.push(Case {
            call: json!({"method": "removeAccents", "arguments": [hex(input)]}),
            bytes: hex(&bytes::remove_accents(input)),
            text: text.map(|value| hex(stringmanipulation::remove_accents(value).as_bytes())),
        });
        cases.push(Case {
            call: json!({"method": "utf8Ansi", "arguments": [hex(input)]}),
            bytes: hex(&bytes::utf8_ansi(input)),
            text: text.map(|value| hex(stringmanipulation::utf8_ansi(value).as_bytes())),
        });

        let list = [
            random.text(2),
            random
                .pick(&[&b""[..], b"a..c", b"..", b"a..", b"\x00..\x20", b" -"])
                .to_vec(),
        ]
        .concat();
        let text_mask = str::from_utf8(&list)
            .ok()
            .and_then(|value| CharacterMask::new(value).ok());
        cases.push(Case {
            call: json!({"method": "trim", "arguments": [hex(input), hex(&list)]}),
            bytes: hex(bytes::trim(input, ByteMask::new(&list))),
            text: text
                .zip(text_mask)
                .map(|(value, mask)| hex(stringmanipulation::trim_chars(value, mask).as_bytes())),
        });
    }
}

/// The `strReplace()` cases on `input`, with a string pair and with two pairs.
fn replace_cases(input: &[u8], random: &mut Random, cases: &mut Vec<Case>) {
    {
        let (search, replace) = (random.text(2), random.text(2));
        cases.push(Case {
            call: json!({"method": "strReplace", "arguments": [hex(&search), hex(&replace), hex(input)]}),
            bytes: hex(&bytes::str_replace(&search, &replace, input)),
            text: all_text(&[&search, &replace, input]).then(|| {
                let [from, to, subject] =
                    [search.as_slice(), replace.as_slice(), input].map(|part| str::from_utf8(part).unwrap());
                hex(stringmanipulation::str_replace(from, to, subject).as_bytes())
            }),
        });

        let pairs = [
            (random.text(1), random.text(2)),
            (random.text(1), random.text(2)),
        ];
        let byte_pairs: Vec<(&[u8], &[u8])> = pairs
            .iter()
            .map(|(from, to)| (from.as_slice(), to.as_slice()))
            .collect();
        cases.push(Case {
            call: json!({"method": "strReplace", "arguments": [
                pairs.iter().map(|(from, _)| hex(from)).collect::<Vec<_>>(),
                pairs.iter().map(|(_, to)| hex(to)).collect::<Vec<_>>(),
                hex(input),
            ]}),
            bytes: hex(&bytes::str_replace_pairs(&byte_pairs, input)),
            text: byte_pairs
                .iter()
                .all(|&(from, to)| all_text(&[from, to, input]))
                .then(|| {
                    let text_pairs: Vec<(&str, &str)> = byte_pairs
                        .iter()
                        .map(|&(from, to)| {
                            (str::from_utf8(from).unwrap(), str::from_utf8(to).unwrap())
                        })
                        .collect();
                    hex(stringmanipulation::str_replace_pairs(
                        &text_pairs,
                        str::from_utf8(input).unwrap(),
                    )
                    .as_bytes())
                }),
        });
    }
}

/// One `isValidDate()` case with a generated format and date.
fn date_case(random: &mut Random) -> Case {
    {
        let raw_format = random.date_format();
        // T is a timezone in PHP formats, so the format escapes it; the generated date has it bare.
        let format: Vec<u8> = raw_format
            .iter()
            .flat_map(|&byte| {
                if byte == b'T' {
                    vec![b'\\', b'T']
                } else {
                    vec![byte]
                }
            })
            .collect();
        let date = random.date(&raw_format);
        let parsed = DateFormat::new(&format).unwrap();
        Case {
            call: json!({"method": "isValidDate", "arguments": [hex(&date), hex(&format)]}),
            bytes: Value::Bool(bytes::is_valid_date(&date, &parsed)),
            text: str::from_utf8(&date)
                .ok()
                .map(|value| Value::Bool(stringmanipulation::is_valid_date(value, &parsed))),
        }
    }
}

/// Every generated call gives PHP's result through the byte API and the `&str` API.
#[test]
fn rust_gives_php_results_for_generated_inputs() {
    let Ok(library) = std::env::var("STRINGMANIPULATION_PHP") else {
        eprintln!("STRINGMANIPULATION_PHP is not set: the PHP parity test did not run");
        return;
    };

    let cases = cases();
    let oracle = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/oracle.php");
    let binary =
        std::env::var("STRINGMANIPULATION_PHP_BINARY").unwrap_or_else(|_| "php".to_owned());
    // PHP warns on a malformed trim() range; the warning must not reach the JSON on stdout. PHP
    // reads dates in UTC, so a default timezone with daylight saving must not change a result.
    let mut php = Command::new(binary)
        .args([
            "-d",
            "display_errors=stderr",
            "-d",
            "error_reporting=0",
            "-d",
            "xdebug.mode=off",
            "-d",
            "date.timezone=Europe/Amsterdam",
        ])
        .args([oracle, &library])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("PHP runs");

    let mut stdin = php.stdin.take().unwrap();
    let calls: Vec<String> = cases.iter().map(|case| case.call.to_string()).collect();
    let writer = std::thread::spawn(move || {
        for call in calls {
            writeln!(stdin, "{call}").unwrap();
        }
    });

    let answers: Vec<Value> = BufReader::new(php.stdout.take().unwrap())
        .lines()
        .map(|line| {
            let answer: Value = serde_json::from_str(&line.unwrap()).unwrap();
            // PHP throws for a NUL byte in a date, where the crate answers false by design.
            if answer.get("thrown").is_some() {
                Value::Bool(false)
            } else {
                answer["result"].clone()
            }
        })
        .collect();
    writer.join().unwrap();
    assert!(php.wait().unwrap().success(), "the oracle failed");
    assert_eq!(answers.len(), cases.len(), "the oracle answered every call");

    let mut failures = Vec::new();
    for (case, php_result) in cases.iter().zip(&answers) {
        if &case.bytes != php_result {
            failures.push(format!(
                "bytes {}: rust {} php {php_result}",
                case.call, case.bytes
            ));
        }

        if let Some(text) = &case.text
            && text != php_result
        {
            failures.push(format!("str {}: rust {text} php {php_result}", case.call));
        }
    }

    assert!(
        failures.is_empty(),
        "{} of {} calls differ from PHP:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
    eprintln!("{} generated calls match PHP", cases.len());
}
