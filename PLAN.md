# PLAN: Block 1 (Triage), PR 3: read Producer and Creator metadata

Branch: `triage/03-read-producer-and-creator-metadata`. This plan covers this PR only. Later PRs get their own section.

## Shared contract

- Rust, edition 2024, one Cargo package named `pdf-triage` at the repo root. These already exist from PRs 1 and 2. Do not change them:
  - `src/lib.rs`: the library (crate name `pdf_triage`). It has `PageRecord`, `write_jsonl`, `list_pdfs` and a `#[cfg(test)] mod tests` block at the bottom. That block already has the helper `touch`.
  - `src/main.rs`: the binary. It prints one line. **Do not touch `main.rs` in this PR.** The scan command comes in PR 8.
- **PDF library decision.** This is the first PR that opens PDFs, so it settles which library we use:
  - We use **`lopdf`**. It is pure Rust and MIT licensed (permissive). It needs no native DLL, so it builds the same way on Windows and in Docker. It can read the trailer and the Info dictionary, and it can also write small PDFs, so the tests can generate their own fixtures.
  - We rejected MuPDF and its Rust bindings because they are AGPL.
  - We are not adding Pdfium (`pdfium-render`) for now. It is permissive, but it needs a native Pdfium binary. We only reconsider it if a later PR needs page rendering that lopdf can't do.
- Dependencies. Add exactly one line under `[dependencies]` in `Cargo.toml`, below `walkdir = "2"`:
  ```toml
  lopdf = "0.38"
  ```
  - Keep the default features. Keep the existing `serde`, `serde_json`, `walkdir` and the dev-dependency `tempfile = "3"`. Add nothing else.
  - `Cargo.lock` will change. That is expected and doesn't count toward the size.
- Quality gate (the harness runs it, not the coder): `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. Use the newest stable Rust. `slice::as_chunks` needs Rust 1.88 or newer.
- Size: under about 100 changed lines of Rust in `src/`. Expect about 45 for the struct, the function and the helper, and about 95 for the tests. Test helpers count as test code.
- Style:
  - Put a `///` doc comment on the new public struct, on each of its fields and on the new public function.
  - Add a short `//` comment wherever Rust does something a beginner might not expect. The exact spots are listed in Milestone 1.
  - Use plain names. No `unwrap()` or `expect()` outside tests.
- No PDF files are committed. Each test builds a tiny PDF in memory with lopdf and saves it into a `tempfile::tempdir()`. The broken-file test writes a few plain text bytes instead.
- **Left for later, not in this PR:**
  - XMP metadata. Some scanners also write `pdf:Producer` into an XML metadata stream. That can be added later if the Info dictionary turns out not to be enough.
  - Matching the producer names against a list of scanner names. That belongs to PR 6 (decide the bucket).
  - Turning errors into error rows, and handling encrypted files. That belongs to PR 7.

## Milestone 1: PdfMetadata and read_metadata

File: `src/lib.rs`. Put the new code below `list_pdfs` and above `#[cfg(test)] mod tests`.

Add this import at the top, below `use serde::{Deserialize, Serialize};` and next to `use walkdir::WalkDir;`. Keep the existing `use` lines as they are:

```rust
use lopdf::{Dictionary, Document};
```

### The struct

```rust
/// The Producer and Creator entries from a PDF's Info dictionary.
/// Scanners and scan software often put their name here, which helps triage.
// Default gives a value with both fields None, used when the PDF has no Info dictionary.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PdfMetadata {
    /// The program that wrote the PDF file (the `/Producer` entry), if present.
    pub producer: Option<String>,
    /// The program that made the original document (the `/Creator` entry), if present.
    pub creator: Option<String>,
}
```

### The public function

Exact signature:

```rust
/// Opens the PDF at `path` and reads its Producer and Creator metadata.
/// A missing Info dictionary or missing entries give `None`, not an error.
/// Returns an error if the file can't be read or is not a valid PDF.
pub fn read_metadata(path: &Path) -> Result<PdfMetadata, lopdf::Error>
```

Body, in this order:

1. `let doc = Document::load(path)?;`
   - Comment: `?` returns lopdf's error as is. A missing file or a broken PDF ends up here.
2. Find the Info dictionary with let-else:
   ```rust
   let Ok(info) = doc
       .trailer
       .get(b"Info")
       .and_then(|obj| doc.dereference(obj))
       .and_then(|(_, obj)| obj.as_dict())
   else {
       return Ok(PdfMetadata::default());
   };
   ```
   - Comment 1: `Info` is usually a reference such as `5 0 R`. `dereference` follows the reference to the real object, and gives back a direct object unchanged.
   - Comment 2: let-else runs the `else` block when the pattern doesn't match, so a missing Info dictionary, or one that isn't a dictionary, means "no metadata". That is not an error.
3. Return:
   ```rust
   Ok(PdfMetadata {
       producer: info_text(&doc, info, b"Producer"),
       creator: info_text(&doc, info, b"Creator"),
   })
   ```

### The private helper (the only one)

```rust
fn info_text(doc: &Document, info: &Dictionary, key: &[u8]) -> Option<String> {
    let (_, value) = info.get(key).and_then(|obj| doc.dereference(obj)).ok()?;
    let bytes = value.as_str().ok()?;
    let text = if let Some(utf16) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let (pairs, _odd_byte) = utf16.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().map(|&pair| u16::from_be_bytes(pair)).collect();
        String::from_utf16_lossy(&units)
    } else {
        bytes.iter().map(|&byte| char::from(byte)).collect()
    };
    let trimmed = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}
```

Put these comments in the helper:

- On the first line: `.ok()?` turns the `Result` into an `Option`, and `?` on an `Option` returns `None` early. A missing key, or a reference that can't be followed, gives `None`.
- On `as_str`: it only succeeds for PDF string objects. A name like `/Scanner` or a number gives `None`.
- On `strip_prefix`: PDF text strings that start with the bytes `FE FF` are UTF-16 big-endian. Otherwise the bytes are PDFDocEncoding, and we read each byte as a Latin-1 character, which is close enough for names.
- On `as_chunks::<2>()`: it splits the slice into `[u8; 2]` pairs plus any leftover byte. It is newer than `chunks_exact(2)` (Rust 1.88), and clippy prefers it. A leftover odd byte is ignored.
- On `from_utf16_lossy`: invalid UTF-16 becomes the replacement character `�` instead of an error.
- On the trim: scan software often pads with spaces or a trailing NUL byte, so we trim both. An empty result gives `None`.
- On `.then(...)`: `bool::then` gives `Some(...)` when the condition is true and `None` otherwise.

If clippy flags `result_large_err` on `read_metadata` (it shouldn't), change the return type to `Result<PdfMetadata, Box<lopdf::Error>>` and use `.map_err(Box::new)?` on the load. Change nothing else.

### Edge cases

1. Both entries present as plain strings: both `Some`.
2. No `Info` in the trailer: `Ok(PdfMetadata::default())`.
3. Only one entry present: that one is `Some` and the other is `None`.
4. UTF-16BE string with the `FE FF` byte-order mark: decoded correctly. Non-ASCII text such as `Äpfel` works.
5. Single-byte string with a byte above 127, such as `0xE9`, is read as Latin-1: `é`.
6. A value that is only spaces or NUL bytes gives `None`. Surrounding spaces and NUL bytes are trimmed.
7. A value that isn't a string (for example the name `/Scanner`) gives `None`, not an error.
8. A value stored as an indirect object is followed and read.
9. Missing file or non-PDF bytes: `Err`, never a panic.

## Milestone 2: unit tests

File: `src/lib.rs`, inside the existing `#[cfg(test)] mod tests` block, below the existing tests.

`use super::*;` already brings in `Path`, `Dictionary` and `Document`. Add this import next to the other `use` lines in the tests module:

```rust
use lopdf::{Object, StringFormat, dictionary};
```

(`cargo fmt` orders the names inside the braces. Accept whatever order it picks.)

Add two test helpers in the tests module:

```rust
/// Builds a minimal valid one-page PDF in memory, with no Info dictionary yet.
fn one_page_doc() -> Document {
    let mut doc = Document::with_version("1.5");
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
    doc
}

/// Adds `info` as an indirect Info dictionary and saves the PDF to `path`.
fn save_with_info(mut doc: Document, info: Dictionary, path: &Path) {
    let info_id = doc.add_object(info);
    doc.trailer.set("Info", info_id);
    doc.save(path).unwrap();
}
```

Note for the coder: inside `dictionary!`, a plain `"text"` value becomes a PDF **name**, not a string. For string values use `Object::string_literal("...")`, or `Object::String(bytes, StringFormat::...)` for raw bytes.

Tests. Each one makes `let dir = tempdir().unwrap();` and `let path = dir.path().join("<name>.pdf");`.

1. `reads_producer_and_creator`
   - Setup: Info is `"Producer" => Object::string_literal("Acme Scan 2.0")` and `"Creator" => Object::string_literal("ScanStation")`.
   - Assert: `read_metadata(&path).unwrap()` equals `PdfMetadata { producer: Some("Acme Scan 2.0".into()), creator: Some("ScanStation".into()) }`.
2. `missing_info_gives_none`
   - Setup: `one_page_doc().save(&path).unwrap();`, with no Info.
   - Assert: the result equals `PdfMetadata::default()`.
3. `missing_one_entry_gives_none_for_it`
   - Setup: Info has only `"Creator" => Object::string_literal("Word")`.
   - Assert: `producer` is `None` and `creator` is `Some("Word".into())`.
4. `decodes_utf16_text`
   - Setup: Producer is `Object::String(vec![0xFE, 0xFF, 0x00, 0xC4, 0x00, 0x70, 0x00, 0x66, 0x00, 0x65, 0x00, 0x6C], StringFormat::Hexadecimal)`.
   - Assert: `producer == Some("Äpfel".into())`.
5. `decodes_single_byte_text`
   - Setup: Creator is `Object::String(b"Caf\xe9".to_vec(), StringFormat::Literal)`.
   - Assert: `creator == Some("Café".into())`.
6. `trims_padding_and_blank_is_none`
   - Setup: Producer is `Object::String(b"  Scan Pro \0".to_vec(), StringFormat::Literal)`. Creator is `Object::string_literal("   ")`.
   - Assert: `producer == Some("Scan Pro".into())` and `creator.is_none()`.
7. `non_string_value_is_none_and_reference_is_followed`
   - Setup: build `let mut doc = one_page_doc();`, then `let producer_id = doc.add_object(Object::string_literal("Ref Producer"));`. Info is `"Producer" => producer_id, "Creator" => "Scanner"`. The `"Scanner"` value becomes a name, not a string.
   - Assert: `producer == Some("Ref Producer".into())` and `creator.is_none()`.
8. `missing_or_broken_file_returns_error`
   - Assert that `read_metadata(&dir.path().join("missing.pdf")).is_err()`.
   - Then `fs::write(&path, b"this is not a pdf").unwrap();` and assert `read_metadata(&path).is_err()`.

Tests 1, 3, 4, 5 and 6 call `save_with_info(one_page_doc(), dictionary! { ... }, &path)`. Test 7 calls `save_with_info(doc, dictionary! { ... }, &path)`.

## Milestone 3: README

File: `README.md`. Make two small changes in plain words:

- Replace the last sentence of the first paragraph with: `Today it has the page record type, a JSON Lines writer, a function that lists every PDF in a folder and its subfolders, and a function that reads a PDF's Producer and Creator metadata.`
- Add a short section `## Reading metadata` after the `## Listing PDFs` section. In three or four sentences, say:
  - `read_metadata` opens a PDF and returns its Producer and Creator from the Info dictionary.
  - Missing entries come back as empty (`None`) rather than as an error.
  - It returns an error for a missing or broken file.
  - PDFs are read with the `lopdf` crate, which is pure Rust and MIT licensed. MuPDF was not used because it is AGPL.
