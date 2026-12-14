# pdf-triage

This is block 1 of the OCR pipeline. It will sort PDF pages into buckets before OCR. Today it has the page record type, a JSON Lines writer, a function that lists every PDF in a folder and its subfolders, and a function that reads a PDF's Producer and Creator metadata.

## Requirements

You need Rust (rustup) to build. Docker comes in a later PR.

## Build, run, test

```sh
cargo build
cargo run
cargo test
```

## Page record

Each row in the JSONL output is a `PageRecord` with eight fields:

| Field    | Type           | Meaning                                      |
|----------|----------------|----------------------------------------------|
| `file`   | `String`       | Path of the PDF, as given to the tool.       |
| `page`   | `u32`          | Page number, starting at 1.                  |
| `doc_id` | `String`       | Stable id of the document (filled in later). |
| `block`  | `String`       | Which pipeline block wrote the row.          |
| `engine` | `Option<String>` | OCR or text engine used; `None` when none ran. |
| `seconds`| `f64`          | Time spent on this page.                     |
| `error`  | `Option<String>` | Error message; `None` when the page was fine. |
| `bucket` | `Option<String>` | Triage bucket; `None` until a later PR decides it. |

## Listing PDFs

`list_pdfs` finds files ending in `.pdf` in any letter case and searches all subfolders. It returns the results sorted by path and does not open the files. It returns an error if the folder is missing or is not a folder.

## Reading metadata

`read_metadata` opens a PDF and returns its Producer and Creator from the Info dictionary. Missing entries come back as `None` rather than as an error. It returns an error for a missing or broken file. PDFs are read with the `lopdf` crate, which is pure Rust and MIT licensed. MuPDF was not used because it is AGPL. Its tests use tiny generated PDFs in tests/fixtures/; see the README there, and rebuild them with cargo run --example make_fixtures.