//! pdf-triage sorts PDF pages into buckets before OCR.

use std::fs::File;
use std::io::{BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

/// One row of the JSONL output: everything known about a single page.
// derive auto-generates debug printing, cloning, equality, and serde JSON support.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageRecord {
    /// Path of the PDF, as given to the tool.
    pub file: String,
    /// Page number, starting at 1.
    pub page: u32,
    /// Stable id of the document (filled in by later PRs).
    pub doc_id: String,
    /// Which pipeline block wrote the row, "triage" here.
    pub block: String,
    /// OCR or text engine used, None when no engine ran.
    pub engine: Option<String>,
    /// Time spent on this page.
    pub seconds: f64,
    /// Error message, None when the page was fine.
    pub error: Option<String>,
    /// Triage bucket, None until a later PR decides it.
    pub bucket: Option<String>,
}

/// Writes records as JSON Lines to the file at `path`, overwriting any existing file.
// &[PageRecord] and &Path borrow without copying or taking ownership.
pub fn write_jsonl(records: &[PageRecord], path: &Path) -> std::io::Result<()> {
    // File::create truncates an existing file or fails if the parent folder is missing.
    // ? returns early from the function on Err.
    let file = File::create(path)?;
    // BufWriter buffers writes in memory for speed.
    // &mut writer lends mutable access so writer is not consumed on the first loop iteration.
    let mut writer = BufWriter::new(file);
    for record in records {
        // to_writer serialises the record as one JSON object; ? converts serde errors to io::Error.
        serde_json::to_writer(&mut writer, record)?;
        // Each line ends with a newline so the file is valid JSON Lines.
        writer.write_all(b"\n")?;
    }
    // flush() pushes buffered bytes to the OS file; without it a write error could be lost.
    writer.flush()
}

/// Lists every PDF file in `folder` and all its subfolders, sorted by path.
/// A file counts as a PDF when its extension is `pdf` in any letter case.
/// Returns an error if `folder` does not exist, is not a folder, or cannot be read.
pub fn list_pdfs(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    // ? returns early on Err; a missing folder gives kind NotFound here.
    let metadata = std::fs::metadata(folder)?;
    if !metadata.is_dir() {
        // walkdir would otherwise treat a single file as the whole "tree".
        return Err(std::io::Error::new(
            ErrorKind::NotADirectory,
            format!("not a folder: {}", folder.display()),
        ));
    }
    let mut pdfs = Vec::new();
    for entry in WalkDir::new(folder) {
        // walkdir yields a Result per entry; ? converts walkdir::Error into io::Error.
        // Any read error (e.g. a subfolder you cannot read) stops the walk and is returned as Err.
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }
        // extension() is None for "readme" or ".pdf"; to_str() is None for non-Unicode;
        // is_some_and is false for None.
        if entry
            .path()
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
        {
            // into_path gives up the entry and hands back its owned PathBuf without copying.
            pdfs.push(entry.into_path());
        }
    }
    // PathBuf sorts part by part (folder names, then file name), same order every run.
    pdfs.sort();
    Ok(pdfs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn sample_record(page: u32) -> PageRecord {
        PageRecord {
            file: format!("{}.pdf", page),
            page,
            doc_id: format!("doc{}", page),
            block: "triage".into(),
            engine: None,
            seconds: page as f64,
            error: None,
            bucket: None,
        }
    }

    #[test]
    fn round_trip_two_records() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("out.jsonl");

        let records = vec![
            PageRecord {
                engine: Some("tesseract".into()),
                error: Some("Ärger \"x\"\nline".into()),
                bucket: Some("text".into()),
                ..sample_record(1)
            },
            sample_record(2),
        ];

        write_jsonl(&records, &path).unwrap();

        let content = fs::read_to_string(&path).unwrap();
        assert!(content.ends_with('\n'));
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 2);

        let parsed: Vec<PageRecord> = lines
            .iter()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();

        assert_eq!(parsed, records);
    }

    #[test]
    fn empty_list_writes_empty_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("empty.jsonl");

        write_jsonl(&[], &path).unwrap();

        assert!(path.exists());
        assert_eq!(fs::metadata(&path).unwrap().len(), 0);
    }

    #[test]
    fn missing_folder_returns_error() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("missing").join("out.jsonl");

        let result = write_jsonl(&[], &path);
        assert!(result.is_err());
        assert!(!dir.path().join("missing").exists());
    }

    #[test]
    fn overwrites_existing_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("out.jsonl");

        let two = vec![sample_record(1), sample_record(2)];
        write_jsonl(&two, &path).unwrap();

        let one = vec![sample_record(3)];
        write_jsonl(&one, &path).unwrap();

        let content = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 1);
        assert_eq!(
            serde_json::from_str::<PageRecord>(lines[0]).unwrap(),
            one[0]
        );
    }

    fn touch(path: &Path) {
        fs::write(path, b"").unwrap();
    }

    #[test]
    fn lists_pdfs_sorted_and_skips_other_files() {
        let dir = tempdir().unwrap();
        touch(&dir.path().join("b.pdf"));
        touch(&dir.path().join("a.pdf"));
        touch(&dir.path().join("notes.txt"));
        touch(&dir.path().join("readme"));
        touch(&dir.path().join("archive.pdf.bak"));

        let result = list_pdfs(dir.path()).unwrap();
        assert_eq!(
            result,
            vec![dir.path().join("a.pdf"), dir.path().join("b.pdf")]
        );
    }

    #[test]
    fn extension_is_case_insensitive() {
        let dir = tempdir().unwrap();
        touch(&dir.path().join("upper.PDF"));
        touch(&dir.path().join("mixed.Pdf"));

        let result = list_pdfs(dir.path()).unwrap();
        assert_eq!(
            result,
            vec![dir.path().join("mixed.Pdf"), dir.path().join("upper.PDF")]
        );
    }

    #[test]
    fn finds_pdfs_in_subfolders() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("sub").join("inner")).unwrap();
        touch(&dir.path().join("sub").join("inner").join("deep.pdf"));
        touch(&dir.path().join("top.pdf"));

        let result = list_pdfs(dir.path()).unwrap();
        assert_eq!(
            result,
            vec![
                dir.path().join("sub").join("inner").join("deep.pdf"),
                dir.path().join("top.pdf"),
            ]
        );
    }

    #[test]
    fn skips_folder_named_like_pdf() {
        let dir = tempdir().unwrap();
        fs::create_dir(dir.path().join("folder.pdf")).unwrap();
        touch(&dir.path().join("folder.pdf").join("inside.pdf"));

        let result = list_pdfs(dir.path()).unwrap();
        assert_eq!(
            result,
            vec![dir.path().join("folder.pdf").join("inside.pdf")]
        );
    }

    #[test]
    fn empty_folder_returns_empty_list() {
        let dir = tempdir().unwrap();
        assert!(list_pdfs(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn missing_folder_returns_not_found() {
        let dir = tempdir().unwrap();
        let result = list_pdfs(&dir.path().join("missing"));
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().kind(), ErrorKind::NotFound);
    }

    #[test]
    fn file_instead_of_folder_returns_error() {
        let dir = tempdir().unwrap();
        touch(&dir.path().join("single.pdf"));
        let result = list_pdfs(&dir.path().join("single.pdf"));
        assert_eq!(result.unwrap_err().kind(), ErrorKind::NotADirectory);
    }
}
