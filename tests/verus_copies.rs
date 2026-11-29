//! The Verus proofs in `verus/` are of copies, so a copy that drifts from the source proves
//! nothing about the crate. This test fails when a copied function body differs from the
//! body of the same function in the file that the copy's `//! Source:` line names.

use std::fs;
use std::path::Path;

/// The lines of the body of the function `name` in `text`: from the line after the first line
/// that ends in `{`, at or after the line that declares the function, up to the closing `}` in
/// column 0. The copies keep the source's indentation, so the lines must match exactly.
fn body<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    let declaration = format!("fn {name}(");
    text.lines()
        .skip_while(|line| !line.contains(&declaration))
        .skip_while(|line| !line.ends_with('{'))
        .skip(1)
        .take_while(|line| *line != "}")
        .collect()
}

/// The names of the executable functions in a Verus file: `fn` lines that are not `spec` or
/// `proof` functions, which have no source to match.
fn copied_functions(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| {
            line.strip_prefix("fn ")
                .or_else(|| line.strip_prefix("pub fn "))
        })
        .filter_map(|rest| rest.split_once('(').map(|(name, _)| name))
        .collect()
}

#[test]
fn verus_copies_match_the_source() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut checked = 0;
    for entry in fs::read_dir(root.join("verus")).unwrap() {
        let path = entry.unwrap().path();
        // A `.DS_Store` or an editor file is not a proof.
        if path.extension().is_none_or(|extension| extension != "rs") {
            continue;
        }

        let copy = fs::read_to_string(&path).unwrap();
        let source_path = copy
            .lines()
            .find_map(|line| line.strip_prefix("//! Source: "))
            .unwrap_or_else(|| panic!("{} has no //! Source: line", path.display()));
        let source = fs::read_to_string(root.join(source_path)).unwrap();
        for name in copied_functions(&copy) {
            let copied = body(&copy, name);
            assert!(
                !copied.is_empty(),
                "{name} in {} has no body",
                path.display()
            );
            assert_eq!(
                copied,
                body(&source, name),
                "{name} in {} differs from {source_path}",
                path.display()
            );
            checked += 1;
        }
    }

    assert!(checked > 0, "no Verus copy was checked");
}
