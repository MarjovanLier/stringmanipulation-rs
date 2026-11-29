//! Differential: each input becomes one library call, answered by the PHP library through
//! `tools/oracle.php` and by the byte API; the two answers must be equal.
//!
//! Set `STRINGMANIPULATION_PHP` to a checkout of the PHP library and, to pick a PHP version,
//! `STRINGMANIPULATION_PHP_BINARY` to its `php`. The oracle runs once per fuzzing process.

#![no_main]

use std::io::{BufRead, BufReader, Write};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, OnceLock};

use libfuzzer_sys::fuzz_target;
use serde_json::{Value, json};
use stringmanipulation::DateFormat;
use stringmanipulation::bytes::{self, ByteMask};
use stringmanipulation_fuzz::split;

/// The oracle's input and output.
type Oracle = (ChildStdin, BufReader<ChildStdout>);

/// Starts PHP with the oracle, as `tests/e2e_php_parity.rs` does, with a timezone other than
/// UTC so the date answers also check that both sides read dates in UTC.
fn oracle() -> &'static Mutex<Oracle> {
    static ORACLE: OnceLock<Mutex<Oracle>> = OnceLock::new();
    ORACLE.get_or_init(|| {
        let library = std::env::var("STRINGMANIPULATION_PHP")
            .expect("set STRINGMANIPULATION_PHP to a checkout of the PHP library");
        let binary =
            std::env::var("STRINGMANIPULATION_PHP_BINARY").unwrap_or_else(|_| "php".to_owned());
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../tools/oracle.php");
        // PHP warns on a malformed trim() range; the warning must not reach the JSON on stdout.
        let mut php = Command::new(binary)
            .args(["-d", "display_errors=stderr", "-d", "error_reporting=0"])
            .args(["-d", "xdebug.mode=off", "-d", "date.timezone=Europe/Amsterdam"])
            .args([script, &library])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("PHP starts");
        let input = php.stdin.take().expect("a pipe to PHP");
        let output = BufReader::new(php.stdout.take().expect("a pipe from PHP"));
        Mutex::new((input, output))
    })
}

/// Bytes as the oracle's hex.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// PHP's answer to `method` with string `arguments`.
fn ask(method: &str, arguments: &[&[u8]]) -> Value {
    let call = json!({
        "method": method,
        "arguments": arguments.iter().map(|argument| hex(argument)).collect::<Vec<_>>(),
    });
    let mut oracle = oracle().lock().expect("the oracle lock");
    writeln!(oracle.0, "{call}").expect("PHP reads the call");
    let mut line = String::new();
    oracle.1.read_line(&mut line).expect("PHP answers");
    serde_json::from_str(&line).expect("a JSON answer")
}

fuzz_target!(|data: &[u8]| {
    let Some((&selector, rest)) = data.split_first() else {
        return;
    };
    // strReplace reads three parts; trim and isValidDate read two, as their targets do.
    let parts = split(rest, if selector % 7 == 4 { 3 } else { 2 });
    let (method, arguments, rust): (&str, Vec<&[u8]>, Value) = match selector % 7 {
        0 => ("searchWords", vec![rest], json!(hex(&bytes::search_words(rest)))),
        1 => ("nameFix", vec![rest], json!(hex(&bytes::name_fix(rest)))),
        2 => ("utf8Ansi", vec![rest], json!(hex(&bytes::utf8_ansi(rest)))),
        3 => ("removeAccents", vec![rest], json!(hex(&bytes::remove_accents(rest)))),
        4 => {
            let result = bytes::str_replace(parts[0], parts[1], parts[2]);
            ("strReplace", parts.clone(), json!(hex(&result)))
        }
        5 => {
            let result = bytes::trim(parts[1], ByteMask::new(parts[0]));
            ("trim", vec![parts[1], parts[0]], json!(hex(result)))
        }
        _ => {
            let Ok(format) = DateFormat::new(parts[0]) else {
                return;
            };
            let valid = bytes::is_valid_date(parts[1], &format);
            ("isValidDate", vec![parts[1], parts[0]], json!(valid))
        }
    };

    let answer = ask(method, &arguments);
    // PHP throws a ValueError for a NUL byte in a date, where the Rust port answers false.
    if answer.get("thrown").is_some() && method == "isValidDate" {
        assert_eq!(rust, json!(false), "{method} {arguments:02x?}");
        return;
    }
    assert_eq!(answer.get("result"), Some(&rust), "{method} {arguments:02x?}");
});
