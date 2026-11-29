//! Replays every call in the PHP library's golden files (`tests/golden/*.json`) against the byte
//! API and, where every input is valid UTF-8, against the `&str` API as well.
//!
//! A golden case names a PHP test and lists the library calls it makes, with the arguments as
//! passed and the result. A string that is not valid UTF-8 is `{"bytes": "<hex>"}`, and the
//! private `isValidTimePart()` takes an object of date parts.

use std::path::Path;

use serde_json::Value;

use crate::bytes::{self, ByteMask};
use crate::date::{self, DateFormat, DateTime};
use crate::{
    CharacterMask, is_valid_date, name_fix, remove_accents, search_words, str_replace,
    str_replace_pairs, trim_chars, utf8_ansi,
};

/// A PHP value as the golden files hold it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Php {
    /// `null`.
    Null,
    /// A boolean.
    Bool(bool),
    /// A string, as bytes.
    Bytes(Vec<u8>),
    /// A list of values.
    List(Vec<Self>),
    /// The date parts that `isValidTimePart()` takes.
    Parts(DateTime),
}

impl Php {
    fn decode(value: &Value) -> Self {
        match value {
            Value::Null => Self::Null,
            Value::Bool(flag) => Self::Bool(*flag),
            Value::String(text) => Self::Bytes(text.clone().into_bytes()),
            Value::Array(items) => Self::List(items.iter().map(Self::decode).collect()),
            Value::Object(object) => match object.get("bytes").and_then(Value::as_str) {
                Some(hex) if object.len() == 1 => Self::Bytes(
                    hex.as_bytes()
                        .chunks(2)
                        .map(|pair| u8::from_str_radix(str::from_utf8(pair).unwrap(), 16).unwrap())
                        .collect(),
                ),
                _ => {
                    let part = |name: &str| object[name].as_i64().unwrap();
                    Self::Parts(DateTime {
                        year: part("year"),
                        month: part("month"),
                        day: part("day"),
                        hour: part("hour"),
                        minute: part("minute"),
                        second: part("second"),
                    })
                }
            },
            Value::Number(_) => panic!("no golden argument is a number: {value}"),
        }
    }

    fn from_text(text: String) -> Self {
        Self::Bytes(text.into_bytes())
    }

    fn bytes(&self) -> &[u8] {
        match self {
            Self::Bytes(bytes) => bytes,
            other @ (Self::Null | Self::Bool(_) | Self::List(_) | Self::Parts(_)) => {
                panic!("expected a string, got {other:?}")
            }
        }
    }

    fn text(&self) -> Option<&str> {
        str::from_utf8(self.bytes()).ok()
    }
}

/// The result of one call through the byte API, and through the `&str` API when it applies.
struct Replay {
    bytes: Php,
    text: Option<Php>,
}

/// The `(search, replace)` pairs for PHP's `str_replace()` argument shapes.
fn pairs<'a>(searches: &'a Php, replacements: &'a Php) -> Vec<(&'a [u8], &'a [u8])> {
    match (searches, replacements) {
        (Php::Bytes(one_search), Php::Bytes(one_replacement)) => {
            vec![(one_search, one_replacement)]
        }
        (Php::List(search_list), Php::List(replacement_list)) => search_list
            .iter()
            .enumerate()
            .map(|(at, item)| {
                (
                    item.bytes(),
                    replacement_list.get(at).map_or(&b""[..], Php::bytes),
                )
            })
            .collect(),
        (Php::List(search_list), Php::Bytes(one_replacement)) => search_list
            .iter()
            .map(|item| (item.bytes(), one_replacement.as_slice()))
            .collect(),
        shape => panic!("str_replace() rejects the argument shape {shape:?}"),
    }
}

fn replay(method: &str, arguments: &[Php]) -> Replay {
    match (method, arguments) {
        ("searchWords" | "nameFix", [Php::Null]) => Replay {
            bytes: Php::Null,
            text: Some(Php::Null),
        },
        // PHP's utf8Ansi() defaults its argument to "", and null also gives "".
        ("utf8Ansi", [] | [Php::Null]) => Replay {
            bytes: Php::Bytes(Vec::new()),
            text: Some(Php::Bytes(Vec::new())),
        },
        ("searchWords", [words]) => Replay {
            bytes: Php::Bytes(bytes::search_words(words.bytes()).into_owned()),
            text: words
                .text()
                .map(|text| Php::from_text(search_words(text).into_owned())),
        },
        ("nameFix", [name]) => Replay {
            bytes: Php::Bytes(bytes::name_fix(name.bytes())),
            text: name.text().map(|text| Php::from_text(name_fix(text))),
        },
        ("utf8Ansi", [value]) => Replay {
            bytes: Php::Bytes(bytes::utf8_ansi(value.bytes()).into_owned()),
            text: value
                .text()
                .map(|text| Php::from_text(utf8_ansi(text).into_owned())),
        },
        ("removeAccents", [string]) => Replay {
            bytes: Php::Bytes(bytes::remove_accents(string.bytes()).into_owned()),
            text: string
                .text()
                .map(|text| Php::from_text(remove_accents(text).into_owned())),
        },
        ("trim", [string, characters]) => Replay {
            bytes: Php::Bytes(
                bytes::trim(string.bytes(), ByteMask::new(characters.bytes())).to_vec(),
            ),
            // A list with a non-ASCII character has no CharacterMask; the &str API rejects it.
            text: string
                .text()
                .zip(
                    characters
                        .text()
                        .and_then(|list| CharacterMask::new(list).ok()),
                )
                .map(|(text, mask)| Php::from_text(trim_chars(text, mask).to_owned())),
        },
        ("strReplace", [searches, replacements, subject]) => {
            let byte_pairs = pairs(searches, replacements);
            let text_pairs: Option<Vec<(&str, &str)>> = byte_pairs
                .iter()
                .map(|&(from, to)| str::from_utf8(from).ok().zip(str::from_utf8(to).ok()))
                .collect();
            let single = matches!(searches, Php::Bytes(_));

            Replay {
                bytes: Php::Bytes(if single {
                    bytes::str_replace(byte_pairs[0].0, byte_pairs[0].1, subject.bytes())
                        .into_owned()
                } else {
                    bytes::str_replace_pairs(&byte_pairs, subject.bytes()).into_owned()
                }),
                text: text_pairs.zip(subject.text()).map(|(text_pairs, text)| {
                    Php::from_text(if single {
                        str_replace(text_pairs[0].0, text_pairs[0].1, text).into_owned()
                    } else {
                        str_replace_pairs(&text_pairs, text).into_owned()
                    })
                }),
            }
        }
        ("isValidDate", [date, rest @ ..]) => {
            let format = match rest {
                [] => DateFormat::DEFAULT,
                [format] => {
                    DateFormat::new(format.bytes()).expect("the golden date formats are supported")
                }
                _ => panic!("isValidDate() takes at most two arguments"),
            };

            Replay {
                bytes: Php::Bool(bytes::is_valid_date(date.bytes(), &format)),
                text: date
                    .text()
                    .map(|text| Php::Bool(is_valid_date(text, &format))),
            }
        }
        ("isValidTimePart", [Php::Parts(parts)]) => Replay {
            bytes: Php::Bool(date::is_valid_time_part(*parts)),
            text: None,
        },
        _ => panic!("no replay for {method}({arguments:?})"),
    }
}

#[test]
fn replays_every_golden_call() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let mut files: Vec<_> = std::fs::read_dir(&directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect();
    files.sort();
    assert_eq!(files.len(), 18, "one golden file per PHP unit test class");

    let (mut calls, mut text_calls, mut failures) = (0, 0, Vec::new());
    for file in &files {
        let cases: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        for case in cases.as_array().unwrap() {
            let label = format!(
                "{}::{}#{}",
                case["testClass"], case["test"], case["dataSet"]
            );
            for (index, call) in case["calls"].as_array().unwrap().iter().enumerate() {
                let method = call["method"].as_str().unwrap();
                let arguments: Vec<Php> = call["arguments"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(Php::decode)
                    .collect();
                let expected = Php::decode(&call["result"]);
                let result = replay(method, &arguments);

                calls += 1;
                if result.bytes != expected {
                    failures.push(format!(
                        "{label}/{index} bytes::{method}{arguments:?}: {:?} != {expected:?}",
                        result.bytes
                    ));
                }

                if let Some(text) = result.text {
                    text_calls += 1;
                    if text != expected {
                        failures.push(format!(
                            "{label}/{index} {method}{arguments:?}: {text:?} != {expected:?}"
                        ));
                    }
                }
            }
        }
    }

    assert!(
        failures.is_empty(),
        "{} of {calls} golden calls differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert!(calls > 900, "only {calls} golden calls replayed");
    eprintln!(
        "replayed {calls} golden calls through the byte API and {text_calls} through the &str API"
    );
}
