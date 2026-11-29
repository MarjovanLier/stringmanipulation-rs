//! Seeds `fuzz/corpus/<target>/` from the golden files in `tests/golden/`, so each target
//! starts from every input the PHP unit tests use, in the layout that target reads.
//!
//! Run from `fuzz/`: `cargo run --example seed`.

use std::fs;
use std::path::Path;

use serde_json::Value;

/// A golden argument as bytes: a string, or `{"bytes": hex}` for bytes that are not UTF-8.
/// `None` for null, a number or an array.
fn bytes(value: &Value) -> Option<Vec<u8>> {
    match value {
        Value::String(text) => Some(text.as_bytes().to_vec()),
        Value::Object(object) => {
            let hex = object.get("bytes")?.as_str()?;
            (0..hex.len())
                .step_by(2)
                .map(|at| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok())
                .collect()
        }
        _ => None,
    }
}

/// The parts in the layout `stringmanipulation_fuzz::split` reads: each part but the last
/// after its length byte. `None` when a part is longer than a length byte can say.
fn joined(parts: &[&[u8]]) -> Option<Vec<u8>> {
    let (last, leading) = parts.split_last()?;
    let mut out = Vec::new();
    for part in leading {
        out.push(u8::try_from(part.len()).ok()?);
        out.extend_from_slice(part);
    }
    out.extend_from_slice(last);
    Some(out)
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut inputs: Vec<(&str, Vec<u8>)> = Vec::new();
    for entry in fs::read_dir(root.join("../tests/golden")).expect("the golden files") {
        let path = entry.expect("a directory entry").path();
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }

        let cases: Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("a golden file")).expect("JSON");
        for call in cases.as_array().into_iter().flatten().flat_map(|case| {
            case["calls"].as_array().cloned().unwrap_or_default()
        }) {
            let arguments: Vec<Option<Vec<u8>>> = call["arguments"]
                .as_array()
                .map(|list| list.iter().map(bytes).collect())
                .unwrap_or_default();
            let first = arguments.first().cloned().flatten().unwrap_or_default();
            let selector = |index: u8, rest: &[u8]| [&[index][..], rest].concat();
            match call["method"].as_str() {
                Some(method @ ("searchWords" | "nameFix" | "utf8Ansi" | "removeAccents")) => {
                    let (target, index) = match method {
                        "searchWords" => ("search_words", 0),
                        "nameFix" => ("name_fix", 1),
                        "utf8Ansi" => ("tables", 2),
                        _ => ("tables", 3),
                    };
                    inputs.push((target, first.clone()));
                    inputs.push(("php_differential", selector(index, &first)));
                }
                Some("strReplace") => {
                    if let [Some(search), Some(replace), Some(subject)] = arguments.as_slice()
                        && let Some(data) = joined(&[search, replace, b"", b"", subject])
                    {
                        inputs.push(("str_replace", data));
                        if let Some(data) = joined(&[search, replace, subject]) {
                            inputs.push(("php_differential", selector(4, &data)));
                        }
                    }
                }
                Some("trim") => {
                    let characters = arguments
                        .get(1)
                        .cloned()
                        .flatten()
                        .unwrap_or_else(|| b" \t\n\r\0\x0B".to_vec());
                    if let Some(data) = joined(&[&characters, &first]) {
                        inputs.push(("trim", data.clone()));
                        inputs.push(("php_differential", selector(5, &data)));
                    }
                }
                Some("isValidDate") => {
                    let format = arguments
                        .get(1)
                        .cloned()
                        .flatten()
                        .unwrap_or_else(|| b"Y-m-d H:i:s".to_vec());
                    if let Some(data) = joined(&[&format, &first]) {
                        inputs.push(("is_valid_date", data.clone()));
                        inputs.push(("php_differential", selector(6, &data)));
                    }
                }
                _ => {}
            }
        }
    }

    for (index, (target, data)) in inputs.iter().enumerate() {
        let directory = root.join("corpus").join(target);
        fs::create_dir_all(&directory).expect("a corpus directory");
        fs::write(directory.join(format!("golden-{index:05}")), data).expect("a corpus file");
    }
    println!("{} seeds", inputs.len());
}
