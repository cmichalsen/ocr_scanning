# Coder rules

Rules learned from review. Read them before writing code.

## Tests

- Write a test for every edge case listed in PLAN.md, not only the happy path. That includes non-ASCII text (in data and in file names), an empty list and a missing folder.
  Do: `error: Some("Ärger \"x\"\nline".into())` or create `ä.pdf` in a listing test. Don't: use only ASCII strings and file names.
  Source: PR 1, PR 3
- Assert what the output contains, not only its shape: parse each line back and compare it to the input, and check the trailing newline. `lines()` ignores a missing final `\n`.
  Do: `assert!(content.ends_with('\n')); assert_eq!(serde_json::from_str::<PageRecord>(lines[0])?, one[0]);` Don't: `assert_eq!(lines.len(), 1);` alone.
  Source: PR 1

## Size

- Check the changed-line count against the PLAN.md size target before finishing, and keep the code short after `cargo fmt`. In tests, use helpers for test data, bind `let root = dir.path();` so expected values fit on one line, and put the call straight into `assert_eq!`.
  Do: `assert_eq!(list_pdfs(root)?, vec![root.join("a.pdf"), root.join("b.pdf")]);` Don't: copy the same 8-field literal into several tests, or write `let result = list_pdfs(dir.path())?;` plus a multi-line `vec![...]`.
  Source: PR 1, PR 3

## Beginner comments

- Add a short `//` comment for every construct PLAN.md asks to be explained, method names included. Go through the PLAN.md list item by item. Say what the construct does and why it is used here.
  Do: `// eq_ignore_ascii_case compares without caring about upper/lower case (ASCII only), so .PDF matches`. Don't: explain `extension()` and `to_str()` but skip the listed `eq_ignore_ascii_case`.
  Source: PR 1, PR 3
- Explain each construct once per file, directly above its first use, and keep the comment accurate. Check what the file already explains from earlier PRs, and don't explain it again.
  Do: write only the new fact (`// A missing folder gives kind NotFound here.`) when `?` is already explained above. Don't: repeat "? returns early on Err", or explain `&mut writer` several lines before it appears.
  Source: PR 1, PR 3

## Style

- Build file paths by chaining `.join()` calls, one segment per call, so that the separators are correct on Windows.
  Do: `dir.join("missing").join("out.jsonl")`. Don't: `dir.join("missing/out.jsonl")`.
  Source: PR 1
- End every file you create or edit with a newline.
  Do: make sure the last line of README.md ends with `\n`. Don't: leave `\ No newline at end of file` in the diff.
  Source: PR 3
