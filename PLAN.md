# PLAN: Block 1 (Triage), PR 2: list PDFs in a folder

Branch: `triage/02-list-pdfs-in-a-folder`. This plan covers this PR only. Later PRs get their own section.

## Shared contract

- Rust, edition 2024, one Cargo package named `pdf-triage` at the repo root. These already exist from PR 1. Do not change them:
  - `src/lib.rs`: the library (crate name `pdf_triage`). It has `PageRecord`, `write_jsonl` and a `#[cfg(test)] mod tests` block at the bottom.
  - `src/main.rs`: the binary. It prints one line. **Do not touch `main.rs` in this PR.** The scan command comes in PR 8.
- Dependencies. Add exactly one line under `[dependencies]` in `Cargo.toml`, below `serde_json = "1"`:
  ```toml
  walkdir = "2"
  ```
  - `walkdir` walks a folder tree, including subfolders. Its license is MIT or Unlicense (permissive), and it is pure Rust. It also turns its errors into `std::io::Error` for us.
  - Keep the existing dependencies as they are: `serde`, `serde_json` and dev-dependency `tempfile = "3"`. Add nothing else.
  - `Cargo.lock` will change. That is expected and doesn't count toward the size.
- Quality gate (the harness runs it, not the coder): `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- Size: under about 100 changed lines of Rust in `src/`. Expect about 25 for the function and about 70 for the tests.
- Style: put a `///` doc comment on the new public function. Add a short `//` comment wherever Rust does something a beginner might not expect: `?` turning a `walkdir::Error` into an `io::Error`, `is_some_and`, `eq_ignore_ascii_case`, `into_path`, and sorting a `Vec<PathBuf>`. Use plain names. No `unwrap()` or `expect()` outside tests.
- No PDF files are committed. Tests create empty files with a `.pdf` name inside a `tempfile::tempdir()`. This function only looks at names, never at file contents.

## Milestone 1: list_pdfs

File: `src/lib.rs`. Put the function below `write_jsonl` and above `#[cfg(test)] mod tests`.

Add these imports at the top. Merge them with the existing `use` lines; don't duplicate them:

```rust
use std::io::{BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};

use walkdir::WalkDir;
```

Exact signature:

```rust
/// Lists every PDF file in `folder` and all its subfolders, sorted by path.
/// A file counts as a PDF when its extension is `pdf` in any letter case.
/// Returns an error if `folder` does not exist, is not a folder, or cannot be read.
pub fn list_pdfs(folder: &Path) -> std::io::Result<Vec<PathBuf>>
```

Behaviour, in this order:

1. `let metadata = std::fs::metadata(folder)?;`. A missing folder returns its `Err` here, with kind `ErrorKind::NotFound`.
2. If `!metadata.is_dir()`, return
   `Err(std::io::Error::new(ErrorKind::NotADirectory, format!("not a folder: {}", folder.display())))`.
   Comment: walkdir would otherwise treat a single file as the whole "tree".
3. Create `let mut pdfs = Vec::new();`, then loop `for entry in WalkDir::new(folder)`:
   - `let entry = entry?;`. Comment: walkdir yields a `Result` for each entry, and `?` converts `walkdir::Error` into `std::io::Error` on its own. Any read error (for example, a subfolder you aren't allowed to read) stops the walk and is returned as `Err`.
   - Skip anything where `!entry.file_type().is_file()`. That covers folders, the root itself and symlinks. walkdir does not follow symlinks by default; leave that default alone.
   - Keep the entry only if
     `entry.path().extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))`.
     Comments: `extension()` gives `None` for names like `readme` or `.pdf`; `to_str()` gives `None` for names that are not valid Unicode, and those are skipped; `is_some_and` is false for `None`.
   - For kept entries, `pdfs.push(entry.into_path());`. Comment: `into_path` gives up the entry and hands back its owned `PathBuf` without copying. The path starts with `folder`, for example `folder.join("sub").join("a.pdf")`.
4. `pdfs.sort();`, then return `Ok(pdfs)`. Comment: `PathBuf` sorts part by part (folder names, then file name), so the order is the same on every run.

Edge cases:

1. Empty folder: returns `Ok` with an empty `Vec`.
2. Missing folder: `Err` with kind `NotFound`, and no panic.
3. Path is a file, even a `.pdf` file: `Err` with kind `NotADirectory`.
4. `upper.PDF` and `mixed.Pdf` are included.
5. `notes.txt`, `readme` (no extension) and `archive.pdf.bak` are excluded.
6. A **folder** named `folder.pdf` is excluded, but PDF files inside it are included.
7. PDFs in nested subfolders, any depth, are included.
8. File contents are never opened, so an empty or broken `.pdf` is still listed. Broken files become error rows in PR 7.

## Milestone 2: unit tests

File: `src/lib.rs`, inside the existing `#[cfg(test)] mod tests` block, below the existing tests. `use super::*;`, `std::fs` and `tempfile::tempdir` are already imported there. `ErrorKind` comes in through `use super::*;` only if it is imported at the top of `lib.rs`; it is, after Milestone 1.

Add one small helper in the tests module:

```rust
fn touch(path: &Path) {
    fs::write(path, b"").unwrap();
}
```

Tests. Each one makes `let dir = tempdir().unwrap();` and builds the expected paths with `dir.path().join(...)`. Use distinct file names in every test, because Windows treats `a.pdf` and `A.PDF` as the same file.

1. `lists_pdfs_sorted_and_skips_other_files`: create `b.pdf`, `a.pdf`, `notes.txt`, `readme` and `archive.pdf.bak`. Assert that `list_pdfs(dir.path()).unwrap()` equals `vec![dir.path().join("a.pdf"), dir.path().join("b.pdf")]`. That checks both the sort order and the filtering.
2. `extension_is_case_insensitive`: create `upper.PDF` and `mixed.Pdf`. Assert the result equals `vec![dir.path().join("mixed.Pdf"), dir.path().join("upper.PDF")]`.
3. `finds_pdfs_in_subfolders`: create the folder `sub/inner` with `fs::create_dir_all`, then the files `sub/inner/deep.pdf` and `top.pdf`. Assert the result equals `vec![dir.path().join("sub").join("inner").join("deep.pdf"), dir.path().join("top.pdf")]`. `"sub"` sorts before `"top.pdf"`.
4. `skips_folder_named_like_pdf`: create the folder `folder.pdf` with `fs::create_dir`, then the file `folder.pdf/inside.pdf`. Assert the result equals `vec![dir.path().join("folder.pdf").join("inside.pdf")]`, so the folder itself is not listed.
5. `empty_folder_returns_empty_list`: on the empty temp dir, assert `list_pdfs(dir.path()).unwrap().is_empty()`.
6. `missing_folder_returns_not_found`: call `list_pdfs(&dir.path().join("missing"))`. Assert `result.is_err()` and `result.unwrap_err().kind() == ErrorKind::NotFound`.
7. `file_instead_of_folder_returns_error`: create `single.pdf`, call `list_pdfs(&dir.path().join("single.pdf"))`, and assert the error kind is `ErrorKind::NotADirectory`.

## Milestone 3: README

File: `README.md`. Make two small changes in plain words:

- Replace the last sentence of the first paragraph with: `Today it has the page record type, a JSON Lines writer, and a function that lists every PDF in a folder and its subfolders.`
- Add a short section `## Listing PDFs` after the page record table. In two or three sentences, say that `list_pdfs` finds files ending in `.pdf` in any letter case, searches subfolders, returns them sorted, and does not open the files. Add that it returns an error if the folder is missing or is not a folder.
