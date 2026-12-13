# Coder rules

Rules learned from review. Read them before writing code.

## Tests

- Write a test for every edge case listed in PLAN.md, not only the happy path. That includes non-ASCII text, an empty list and a missing folder.
  Do: `error: Some("Ärger \"x\"\nline".into())`. Don't: test strings that contain only ASCII.
  Source: PR 1
- Assert what the output contains, not only its shape: parse each line back and compare it to the input, and check the trailing newline. `lines()` ignores a missing final `\n`.
  Do: `assert!(content.ends_with('\n')); assert_eq!(serde_json::from_str::<PageRecord>(lines[0])?, one[0]);` Don't: `assert_eq!(lines.len(), 1);` alone.
  Source: PR 1
- Use a small helper for test data instead of repeating large struct literals. This keeps src/ under the PLAN.md size target.
  Do: `PageRecord { error: Some(..), ..sample_record(1) }`. Don't: copy the same 8-field literal into several tests.
  Source: PR 1

## Beginner comments

- Add a short `//` comment for each Rust construct that PLAN.md asks to be explained, such as `#[derive]`, `&`, `&mut` and `?`. Say what it does and why it is used here.
  Do: `// derive auto-generates Debug printing, Clone, ==, and serde JSON conversion`. Don't: leave `#[derive(...)]` or `&Path` without a comment.
  Source: PR 1
- Put each comment directly above the first line where the construct appears, and keep it accurate. Don't repeat the same explanation elsewhere.
  Do: put the `?` comment ("returns early on Err") above its first use, and say `flush()` sends the buffer "to the OS file". Don't: explain `&mut writer` several lines before it appears, or say "flush to disk".
  Source: PR 1

## Style

- Build file paths by chaining `.join()` calls, one segment per call, so that the separators are correct on Windows.
  Do: `dir.join("missing").join("out.jsonl")`. Don't: `dir.join("missing/out.jsonl")`.
  Source: PR 1
