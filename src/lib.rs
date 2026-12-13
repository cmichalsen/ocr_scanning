//! pdf-triage sorts PDF pages into buckets before OCR.

use std::fs::File;
use std::io::{BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};

use lopdf::{Dictionary, Document};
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

/// Opens the PDF at `path` and reads its Producer and Creator metadata.
/// A missing Info dictionary or missing entries give `None`, not an error.
/// Returns an error if the file can't be read or is not a valid PDF.
pub fn read_metadata(path: &Path) -> Result<PdfMetadata, lopdf::Error> {
    // ? returns lopdf's error as is. A missing file or a broken PDF ends up here.
    let doc = Document::load(path)?;
    // `Info` is usually a reference such as `5 0 R`. `dereference` follows the reference to the
    // real object, and gives back a direct object unchanged.
    // let-else runs the `else` block when the pattern doesn't match, so a missing Info dictionary,
    // or one that isn't a dictionary, means "no metadata". That is not an error.
    let Ok(info) = doc
        .trailer
        .get(b"Info")
        .and_then(|obj| doc.dereference(obj))
        .and_then(|(_, obj)| obj.as_dict())
    else {
        return Ok(PdfMetadata::default());
    };
    Ok(PdfMetadata {
        producer: info_text(&doc, info, b"Producer"),
        creator: info_text(&doc, info, b"Creator"),
    })
}

fn info_text(doc: &Document, info: &Dictionary, key: &[u8]) -> Option<String> {
    // .ok()? turns the Result into an Option, and ? on an Option returns None early. A missing key,
    // or a reference that can't be followed, gives None.
    let (_, value) = info.get(key).and_then(|obj| doc.dereference(obj)).ok()?;
    // as_str only succeeds for PDF string objects. A name like /Scanner or a number gives None.
    let bytes = value.as_str().ok()?;
    // PDF text strings that start with the bytes FE FF are UTF-16 big-endian. Otherwise the bytes
    // are PDFDocEncoding, and we read each byte as a Latin-1 character, which is close enough for
    // names.
    let text = if let Some(utf16) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        // as_chunks::<2>() splits the slice into [u8; 2] pairs plus any leftover byte. It is newer
        // than chunks_exact(2) (Rust 1.88), and clippy prefers it. A leftover odd byte is ignored.
        let (pairs, _odd_byte) = utf16.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().map(|&pair| u16::from_be_bytes(pair)).collect();
        // from_utf16_lossy: invalid UTF-16 becomes the replacement character \u{FFFD} instead of
        // an error.
        String::from_utf16_lossy(&units)
    } else {
        bytes.iter().map(|&byte| char::from(byte)).collect()
    };
    // Scan software often pads with spaces or a trailing NUL byte, so we trim both. An empty
    // result gives None.
    let trimmed = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    // bool::then gives Some(...) when the condition is true and None otherwise.
    (!trimmed.is_empty()).then(|| trimmed.to_string())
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
