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
