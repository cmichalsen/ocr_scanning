# PLAN: Block 1 (Triage), PR 3b: move read_metadata tests to checked-in fixture PDFs

Branch: `triage/03b-move-read-metadata-tests-to-checked-in-f`. This plan covers this PR only. Later PRs get their own section.

## Shared contract

- Rust, edition 2024, one Cargo package named `pdf-triage` at the repo root. These already exist from PRs 1 to 3:
  - `src/lib.rs` has `PageRecord`, `write_jsonl`, `list_pdfs`, `PdfMetadata`, `read_metadata` and the private helper `info_text`. At the bottom is a `#[cfg(test)] mod tests` block. It already contains the test helpers `sample_record`, `touch`, `one_page_doc` and `save_with_info`, and the imports `use super::*;`, `use lopdf::{Object, StringFormat, dictionary};`, `use std::fs;` and `use tempfile::tempdir;`.
  - `src/main.rs` prints one line. **Do not touch `main.rs` in this PR.**
- **This PR changes no library code.** `PdfMetadata`, `read_metadata` and `info_text` stay exactly as they are. The PR adds a fixture generator and four small checked-in PDFs, then points four `read_metadata` tests at those files.
- Dependencies: **no change to `Cargo.toml`.** `lopdf = "0.38"` is already a normal dependency, so `examples/make_fixtures.rs` can use it. Cargo finds files in `examples/` on its own, so no `[[example]]` section is needed. Add nothing else.
- Fixture workflow (from the build rules):
  - The coder writes `examples/make_fixtures.rs`.
  - The pipeline runs `cargo run --example make_fixtures`, which writes the PDFs into `tests/fixtures/`, and commits them.
  - Tests load the files through `Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name)`.
  - Four files with these names may already be in `tests/fixtures/` from an earlier attempt. The generator overwrites them. Keep these exact file names.
- **Owner action needed. The coder can't do this and must not try. The PDFs won't commit without it:**
  - `.gitignore` has `*.pdf`, so git ignores the fixtures. Add this line below `*.pdf`: `!tests/fixtures/*.pdf`
  - `.gitattributes` has `* text=auto eol=lf`. A PDF stores byte offsets, so changing line endings would break it. Add: `tests/fixtures/*.pdf binary`
  - Both lines fit the data rule. These are tiny generated PDFs, not sample PDFs.
- Quality gate (the harness runs it): `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, using the newest stable Rust. `--all-targets` also builds and lints `examples/make_fixtures.rs`, so it must be clippy-clean too.
- Size:
  - `examples/make_fixtures.rs` is about 55 lines. It is fixture tooling.
  - `src/lib.rs` changes about 40 test lines: four tests replaced or added, plus one test helper.
  - Non-test library code: 0 lines.
- Style:
  - No `unwrap()`/`expect()` in the example. It returns `Result` and uses `?`. Tests may use `unwrap()`.
  - Put a `//!` doc comment at the top of the example and a `///` on its helper. There are no new public items.
  - Add a short `//` comment wherever Rust does something a beginner might not expect. The spots are listed below.
  - Use inline format args where the argument is a plain variable (`{name}`). Current clippy (`uninlined_format_args`) wants that.
- **Left for later (PR 3c, its own small PR):** five more `read_metadata` tests still build PDFs with lopdf in code. They move to fixtures in PR 3c, and once they have moved, the test helpers `one_page_doc` and `save_with_info` get deleted:
  - `reads_producer_and_creator`
  - `missing_one_entry_gives_none_for_it`
  - `decodes_single_byte_text`
  - `trims_padding_and_blank_is_none`
  - `non_string_value_is_none_and_reference_is_followed`

  This PR does only the four edge cases the owner named, to stay inside the size rule. `missing_or_broken_file_returns_error` writes plain text bytes, not a PDF, so it stays as it is.

## Milestone 1: the fixture generator

File: `examples/make_fixtures.rs` (new). Write it exactly like this, comments included:

```rust
//! Writes the small PDF fixtures used by the read_metadata tests into tests/fixtures/.
//! Run with `cargo run --example make_fixtures`. Running it again overwrites the files
//! with the same content, because lopdf adds no dates or random ids.

use std::error::Error;
use std::fs;
use std::path::Path;

use lopdf::{Document, Object, StringFormat, dictionary};

fn main() -> Result<(), Box<dyn Error>> {
    // env! reads CARGO_MANIFEST_DIR when compiling: the folder that holds Cargo.toml.
    // So the files land in the repo, whatever folder you run the command from.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures");
    fs::create_dir_all(&dir)?;

    // Each entry: file name, and the object the trailer's /Info points to (None = no /Info).
    let fixtures: [(&str, Option<Object>); 4] = [
        (
            "producer_utf8_bom.pdf",
            // EF BB BF is the UTF-8 byte-order mark; C3 84 is "Ä" in UTF-8.
            Some(Object::Dictionary(dictionary! {
                "Producer" => Object::String(
                    b"\xEF\xBB\xBFScan \xC3\x84".to_vec(),
                    StringFormat::Literal,
                ),
            })),
        ),
        (
            "producer_utf16.pdf",
            // FE FF marks UTF-16 big-endian; then two bytes per letter: "Äpfel".
            Some(Object::Dictionary(dictionary! {
                "Producer" => Object::String(
                    vec![0xFE, 0xFF, 0x00, 0xC4, 0x00, 0x70, 0x00, 0x66, 0x00, 0x65, 0x00, 0x6C],
                    StringFormat::Hexadecimal,
                ),
            })),
        ),
        ("no_info.pdf", None),
        (
            "info_not_dict.pdf",
            // /Info points to a string object instead of a dictionary.
            Some(Object::string_literal("not a dictionary")),
        ),
    ];

    // Looping over an array by value moves each (name, info) pair out of it.
    for (name, info) in fixtures {
        let path = dir.join(name);
        // save needs a mutable Document; a temporary value can be borrowed mutably too.
        one_page_pdf(info).save(&path)?;
        println!("wrote {}", path.display());
    }
    Ok(())
}

/// Builds a minimal valid one-page PDF. When `info` is `Some`, it is stored as its
/// own object and the trailer's `/Info` entry points to it.
fn one_page_pdf(info: Option<Object>) -> Document {
    let mut doc = Document::with_version("1.5");
    // Reserve the Pages id first, because the Page must name its Parent before Pages exists.
    let pages_id = doc.new_object_id();
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    // `if let Some(x)` runs the block only when there is a value.
    if let Some(info) = info {
        let info_id = doc.add_object(info);
        doc.trailer.set("Info", info_id);
    }
    doc
}
```

Notes for the coder:
- `Box<dyn Error>` lets `?` pass on both `std::io::Error` (from `create_dir_all`) and `lopdf::Error` (from `save`). Add this as a one-line comment above `fn main`.
- Inside `dictionary!`, a plain `"text"` value becomes a PDF **name**. String values must use `Object::String(...)` or `Object::string_literal(...)`, as above.
- `save` returns the written `File`, and the `?;` drops it. That is fine.
- Let `cargo fmt` format the long `vec![...]` line any way it likes.

Edge cases the four files cover:
1. `producer_utf8_bom.pdf`: the Producer starts with the UTF-8 BOM. Expected result: `"Scan Ä"`, with the BOM removed.
2. `producer_utf16.pdf`: the Producer is UTF-16BE with `FE FF`. Expected result: `"Äpfel"`.
3. `no_info.pdf`: the trailer has no `/Info`. Expected result: both fields `None`, and no error.
4. `info_not_dict.pdf`: `/Info` points to a string object. Expected result: both fields `None`, and no error.

The crate compiles after this milestone. The tests don't use the files yet.

## Milestone 2: unit tests

File: `src/lib.rs`, inside the existing `#[cfg(test)] mod tests` block only. No new imports are needed, because `use super::*;` already brings in `Path` and `PathBuf`.

Add this helper just above the test `reads_producer_and_creator`:

```rust
/// Path of a checked-in fixture file under tests/fixtures.
fn fixture(name: &str) -> PathBuf {
    // CARGO_MANIFEST_DIR is fixed at compile time, so tests find the files from any folder.
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name);
    assert!(
        path.is_file(),
        "missing fixture {}; run `cargo run --example make_fixtures`",
        path.display()
    );
    path
}
```

Replace the bodies of three existing tests, keeping their names, and add one new test. Every other test stays exactly as it is. `one_page_doc`, `save_with_info`, `Object`, `StringFormat`, `fs` and `tempdir` are all still used by the remaining tests, so no import becomes unused.

1. `missing_info_gives_none` (replace the body)
   ```rust
   assert_eq!(
       read_metadata(&fixture("no_info.pdf")).unwrap(),
       PdfMetadata::default()
   );
   ```
2. `info_not_a_dictionary_gives_none` (new; put it right after `missing_info_gives_none`)
   ```rust
   assert_eq!(
       read_metadata(&fixture("info_not_dict.pdf")).unwrap(),
       PdfMetadata::default()
   );
   ```
3. `decodes_utf16_text` (replace the body)
   ```rust
   assert_eq!(
       read_metadata(&fixture("producer_utf16.pdf")).unwrap(),
       PdfMetadata {
           producer: Some("Äpfel".into()),
           creator: None
       }
   );
   ```
4. `decodes_utf8_bom_text` (replace the body)
   ```rust
   assert_eq!(
       read_metadata(&fixture("producer_utf8_bom.pdf")).unwrap(),
       PdfMetadata {
           producer: Some("Scan Ä".into()),
           creator: None
       }
   );
   ```

Remove the old `tempdir()`, `path` and `save_with_info` lines from those three tests. Each test body is now just the assertion.

If `info_not_a_dictionary_gives_none` fails because `read_metadata` returns `Err`, don't change library code or the assertion. Report it in review as a finding.

## Milestone 3: README

1. New file `tests/fixtures/README.md`, with exactly this content:

   ```markdown
   # Test fixtures

   Tiny generated PDFs used by the `read_metadata` unit tests in `src/lib.rs`.
   They contain no real documents: each is a blank one-page PDF built with the `lopdf` crate.

   | File | What it tests |
   |------|---------------|
   | `producer_utf8_bom.pdf` | Producer is UTF-8 with a byte-order mark (`EF BB BF`); expected `Scan Ä`. |
   | `producer_utf16.pdf` | Producer is UTF-16 big-endian with `FE FF`; expected `Äpfel`. |
   | `no_info.pdf` | The trailer has no `/Info` entry; both fields are `None`. |
   | `info_not_dict.pdf` | `/Info` points to a string, not a dictionary; both fields are `None`. |

   ## How they were made

   All files are written by `examples/make_fixtures.rs`. To rebuild them:

   ```sh
   cargo run --example make_fixtures
   ```

   The output is the same every run. Commit the regenerated files.
   ```

2. `README.md`: at the end of the `## Reading metadata` section, add one sentence: `Its tests use tiny generated PDFs in tests/fixtures/; see the README there, and rebuild them with cargo run --example make_fixtures.`
