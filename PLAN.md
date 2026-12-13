# PLAN: Block 1 (Triage), PR 1: page record and JSON Lines writer

Branch: `triage/01-page-record-jsonl`. This plan covers this PR only. Later PRs get their own section.

## Shared contract

- Rust, edition 2024, one Cargo package named `pdf-triage` at the repo root.
- The package has two crates:
  - `src/lib.rs`: the library (crate name `pdf_triage`). All real code and its unit tests live here.
  - `src/main.rs`: the binary. For now it only prints one line.
  - Why two crates: in a binary-only crate, a function that `main` never calls is "dead code", and
    `cargo clippy -- -D warnings` fails on it. Public items in a library are not dead code.
- Dependencies (exact lines for `Cargo.toml`):
  - `[dependencies]` `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`
  - `[dev-dependencies]` `tempfile = "3"`
  - Nothing else.
- Quality gate (run by the harness, not by the coder): `cargo fmt --check`,
  `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- Size: under about 100 changed lines of Rust (`src/`), not counting `Cargo.lock`.
- Style: a `///` doc comment on the struct, on each field, and on the function. A short `//` comment
  wherever Rust does something a beginner might not expect (`?`, `&`, derive macros, `BufWriter`
  and `flush`). Plain names. No `unwrap()` or `expect()` outside tests.

## Milestone 1: project setup and PageRecord

Files: `Cargo.toml`, `src/lib.rs`, `src/main.rs`.

`Cargo.toml`: `[package]` with `name = "pdf-triage"`, `version = "0.1.0"`, `edition = "2024"`,
`description = "Sort PDF pages into buckets before OCR"`, plus the dependencies above.

`src/lib.rs`: a module doc comment (`//!`) of one or two lines, then:

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageRecord {
    pub file: String,           // path of the PDF, as given to the tool
    pub page: u32,              // page number, starting at 1
    pub doc_id: String,         // stable id of the document (filled in by later PRs)
    pub block: String,          // which pipeline block wrote the row, "triage" here
    pub engine: Option<String>, // OCR or text engine used, None when no engine ran
    pub seconds: f64,           // time spent on this page
    pub error: Option<String>,  // error message, None when the page was fine
    pub bucket: Option<String>, // triage bucket, None until a later PR decides it
}
```

Fields keep exactly this order and these names (they are the shared JSON format for every block).
`None` is written as JSON `null`; do not add `skip_serializing_if`.

`src/main.rs`: `fn main()` prints exactly `pdf-triage: nothing to do yet (PDF reading comes in a later PR)`.

## Milestone 2: write_jsonl

File: `src/lib.rs` (add below the struct).

```rust
pub fn write_jsonl(records: &[PageRecord], path: &Path) -> std::io::Result<()>
```

- Creates the file at `path`, or truncates it if it exists.
- Writes each record as one JSON object on its own line (JSON Lines), in the order given,
  each line ending with `\n`. No pretty printing, no trailing extra blank line.
- Uses `std::io::BufWriter` around the file and calls `flush()` before returning, so a write
  error is returned instead of being lost when the writer is dropped.
- Uses `serde_json::to_writer`. Errors use the `?` operator; `serde_json::Error` converts into
  `std::io::Error` on its own.
- Does not create missing folders: a path inside a missing folder returns the `Err` from
  `File::create`.

Edge cases:
1. Empty slice: the file is created and is empty (0 bytes).
2. Parent folder missing: returns `Err`, no panic, no folder is created.
3. Existing file: it is overwritten, not appended to.
4. Text with quotes, newlines or non-ASCII (e.g. `"Ärger \"x\"\nline"`) stays on one line
   and reads back unchanged.

## Milestone 3: unit tests

File: `src/lib.rs`, in a `#[cfg(test)] mod tests` block at the bottom, using `tempfile::tempdir()`.

1. `round_trip_two_records`: write two records (one with all `Option`s `Some`, one with all `None`,
   and one string containing a quote, a newline and a non-ASCII letter), read the file back,
   check it has exactly 2 lines, parse each line with `serde_json::from_str::<PageRecord>`, and
   assert the parsed records equal the originals.
2. `empty_list_writes_empty_file`: write `&[]`, assert the file exists and its length is 0.
3. `missing_folder_returns_error`: path `dir/missing/out.jsonl` where `missing` does not exist;
   assert the result `is_err()` and that `missing` was not created.
4. `overwrites_existing_file`: write two records, then one record to the same path, assert the
   file has exactly 1 line.

## Milestone 4: README

File: `README.md`. Short, plain words:
- What it does (two sentences: this is block 1 of the OCR pipeline; it will sort PDF pages into
  buckets before OCR; today it only has the page record type and a JSON Lines writer).
- What you need: Rust (rustup) to build. Docker comes in a later PR.
- Build: `cargo build`. Run: `cargo run`. Tests: `cargo test`.
- The page record: a small table of the 8 fields, their types and meaning.
