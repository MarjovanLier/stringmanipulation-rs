//! Throughput of each function on short and long inputs, for comparison with the PHP library's
//! `PHPBench` suite.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use stringmanipulation::{
    DateFormat, is_valid_date, name_fix, remove_accents, search_words, utf8_ansi,
};

/// A sentence with accents, punctuation and capitals, repeated to about 4 KiB.
fn long_text() -> String {
    "Crème Brûlée at Café Münchën, (Société Générale) / Ærøskøbing: \"Ørsted\" & Ðakovo. "
        .repeat(48)
}

/// One benchmark per public function, on inputs that take its main paths.
fn functions(criterion: &mut Criterion) {
    let long = long_text();
    let format = DateFormat::new("d-m-Y H:i:s").unwrap_or(DateFormat::DEFAULT);

    let _ = criterion.bench_function("search_words/short", |bench| {
        bench.iter(|| search_words(black_box("John_Doe@Example.com")));
    });
    let _ = criterion.bench_function("search_words/4k", |bench| {
        bench.iter(|| search_words(black_box(&long)));
    });
    let _ = criterion.bench_function("remove_accents/4k", |bench| {
        bench.iter(|| remove_accents(black_box(&long)));
    });
    let _ = criterion.bench_function("remove_accents/ascii", |bench| {
        bench.iter(|| remove_accents(black_box("plain ascii text")));
    });
    let _ = criterion.bench_function("utf8_ansi/4k", |bench| {
        bench.iter(|| utf8_ansi(black_box(&long)));
    });
    let _ = criterion.bench_function("name_fix/short", |bench| {
        bench.iter(|| name_fix(black_box("mcdonald-van der waals")));
    });
    let _ = criterion.bench_function("is_valid_date", |bench| {
        bench.iter(|| is_valid_date(black_box("29-02-2024 23:59:59"), black_box(&format)));
    });
}

criterion_group!(benches, functions);
criterion_main!(benches);
