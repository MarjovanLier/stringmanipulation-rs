# Graph Report - stringmanipulation-rs  (2026-11-29)

## Corpus Check
- 31 files · ~38,259 words
- Verdict: corpus is large enough that graph structure adds value.

## Summary
- 96 nodes · 186 edges · 9 communities (8 shown, 1 thin omitted)
- Extraction: 99% EXTRACTED · 1% INFERRED · 0% AMBIGUOUS · INFERRED: 1 edges (avg confidence: 0.8)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `6e8d2fcc`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- Random
- Php
- lib.rs
- NonAsciiCharacter
- Cow
- bytes.rs
- name_fix
- stringmanipulation
- .new

## God Nodes (most connected - your core abstractions)
1. `Random` - 12 edges
2. `Php` - 10 edges
3. `name_fix()` - 9 edges
4. `cases()` - 9 edges
5. `text()` - 8 edges
6. `text_cases()` - 8 edges
7. `replace_cases()` - 8 edges
8. `ByteMask` - 7 edges
9. `Replay` - 7 edges
10. `Case` - 7 edges

## Surprising Connections (you probably didn't know these)
- `Replay` --calls--> `trim_chars()`  [INFERRED]
  src/golden.rs → src/lib.rs
- `CharacterMask` --references--> `ByteMask`  [EXTRACTED]
  src/lib.rs → src/bytes.rs

## Import Cycles
- None detected.

## Communities (9 total, 1 thin omitted)

### Community 0 - "Random"
Cohesion: 0.27
Nodes (13): T, all_text(), Case, cases(), date_case(), hex(), Random, replace_cases() (+5 more)

### Community 1 - "Php"
Cohesion: 0.24
Nodes (10): DateTime, pairs(), Php, Replay, replays_every_golden_call(), Option, Self, String (+2 more)

### Community 2 - "lib.rs"
Cohesion: 0.29
Nodes (13): is_valid_date(), name_fix(), remove_accents(), Cow, DateFormat, String, search_words(), str_replace() (+5 more)

### Community 3 - "NonAsciiCharacter"
Cohesion: 0.25
Nodes (7): Display, Error, Formatter, Result, CharacterMask, NonAsciiCharacter, Self

### Community 4 - "Cow"
Cohesion: 0.31
Nodes (9): Fn, collapse_spaces(), remove_accents(), Cow, search_words(), str_replace(), str_replace_pairs(), then() (+1 more)

### Community 6 - "name_fix"
Cohesion: 0.43
Nodes (6): ByteSet, ByteMask, capitalise_words(), lowercase_particles(), name_fix(), trim()

### Community 7 - "stringmanipulation"
Cohesion: 0.29
Nodes (6): Functions, How the port is tested, Licence, stringmanipulation, Tables, Where the Rust API differs from PHP

### Community 8 - ".new"
Cohesion: 0.33
Nodes (5): capitalise_prefixes(), prefix_run(), Option, Self, Vec

## Knowledge Gaps
- **5 isolated node(s):** `Functions`, `Where the Rust API differs from PHP`, `How the port is tested`, `Tables`, `Licence`
  These have ≤1 connection - possible missing edges or undocumented components.
- **1 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `ByteMask` connect `name_fix` to `.new`, `lib.rs`, `NonAsciiCharacter`, `bytes.rs`?**
  _High betweenness centrality (0.275) - this node is a cross-community bridge._
- **Why does `Replay` connect `Php` to `lib.rs`?**
  _High betweenness centrality (0.101) - this node is a cross-community bridge._
- **What connects `Functions`, `Where the Rust API differs from PHP`, `How the port is tested` to the rest of the system?**
  _5 weakly-connected nodes found - possible documentation gaps or missing edges._