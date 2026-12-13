# pdf-triage

This is block 1 of the OCR pipeline. It will sort PDF pages into buckets before OCR. Today it only has the page record type and a JSON Lines writer.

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