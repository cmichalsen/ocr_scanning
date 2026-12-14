# Coder rules

Rules learned from review. Read them before writing code.

## Tests

- Write a test for every edge case listed in PLAN.md, not only the happy path, and cover every part of each edge case ("spaces or NUL bytes" means both). This includes non-ASCII text (in data and in file names), an empty list and a missing folder.
  Do: `error: Some("Ärger \"x\"\nline".into())`, create `ä.pdf` in a listing test, or use `b" \0 \0"` for a blank value. Don't: use only ASCII, or test only `"   "` when NUL bytes are listed too.
  Source: PR 1, PR 3, PR 5
- Assert what the output contains, not only its shape: parse each line back and compare it to the input, and check the trailing newline. `lines()` ignores a missing final `\n`.
  Do: `assert!(content.ends_with('\n')); assert_eq!(serde_json::from_str::<PageRecord>(lines[0])?, one[0]);` Don't: `assert_eq!(lines.len(), 1);` alone.
  Source: PR 1

## Size

- Check the changed-line count against the PLAN.md size target before finishing, and keep the code short after `cargo fmt`. In tests, use helpers for test data, put the call straight into `assert_eq!`, and bind long arguments to a `let` first so that rustfmt keeps the call on one line. Write bytes as a byte-string literal.
  Do: `let info = dictionary! { "Creator" => Object::string_literal("Word") };` then `save_with_info(one_page_doc(), info, &path);`, and `b"\xFE\xFF\x00p".to_vec()`. Don't: pass a `dictionary! { ... }` inline (rustfmt splits it over 5-8 lines) or write a multi-line `vec![0xFE, ...]`.
  Source: PR 1, PR 3, PR 5

## Libraries

- Before hand-writing a helper, check whether the library already has a function for it.
  Do: use lopdf's own string decoding (`decode_text_string`). Don't: write a `decode_pdf_text` helper by hand.
  Source: PR 5

## Beginner comments

- Add a short `//` comment for every construct PLAN.md asks to be explained, method names included. Go through the PLAN.md list item by item, say what the construct does and why it is used here, and wrap code names in backticks.
  Do: `// \`eq_ignore_ascii_case\` compares without caring about upper/lower case (ASCII only), so .PDF matches`. Don't: skip a listed construct, or write code names like as_str without backticks.
  Source: PR 1, PR 3, PR 5
- Explain each construct once per file, directly above its first use, and keep the comment accurate and plain. Check what the file already explains from earlier PRs, and write characters as themselves, not as Rust escapes.
  Do: write only the new fact (`// A missing folder gives kind NotFound here.`) and "the replacement character `�` (U+FFFD)". Don't: repeat "? returns early on Err", or write `\u{FFFD}` in a comment.
  Source: PR 1, PR 3, PR 5

## Style

- Build file paths by chaining `.join()` calls, one segment per call, so that the separators are correct on Windows.
  Do: `dir.join("missing").join("out.jsonl")`. Don't: `dir.join("missing/out.jsonl")`.
  Source: PR 1
- End every file you create or edit with a newline, including files that already lacked one before your PR, and check the diff for it before finishing.
  Do: make sure the last lines of README.md and Cargo.toml (`tempfile = "3"`) end with `\n`. Don't: leave `\ No newline at end of file` anywhere in the diff.
  Source: PR 3, PR 5
