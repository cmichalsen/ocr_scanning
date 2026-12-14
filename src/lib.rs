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
    // lopdf's error is returned as is; a missing file or broken PDF ends up here.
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
    // `.ok()?` turns the `Result` into an `Option`, and `?` on an `Option` returns `None` early.
    // A missing key, or a reference that can't be followed, gives `None`.
    let (_, value) = info.get(key).and_then(|obj| doc.dereference(obj)).ok()?;
    // decode_text_string handles UTF-16BE with an FE FF start, UTF-8 with a BOM, and PDFDocEncoding.
    // It returns a Result, and .ok()? turns any failure, including a value that isn't a PDF string
    // such as the name /Scanner, into None.
    let text = lopdf::decode_text_string(value).ok()?;
    // decode_text_string can leave a UTF-8 byte-order mark as a leading U+FEFF, and is_whitespace
    // does not count U+FEFF as whitespace, so we trim it explicitly along with spaces and NUL.
    let trimmed = text.trim_matches(|c: char| c.is_whitespace() || c == '\0' || c == '\u{FEFF}');
    // `bool::then` gives `Some(...)` when the condition is true and `None` otherwise.
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{Object, StringFormat, dictionary};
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

    /// Path of a checked-in fixture file under tests/fixtures.
    fn fixture(name: &str) -> PathBuf {
        // CARGO_MANIFEST_DIR is fixed at compile time, so tests find the files from any folder.
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join(name);
        assert!(
            path.is_file(),
            "missing fixture {}; run `cargo run --example make_fixtures`",
            path.display()
        );
        path
    }

    #[test]
    fn reads_producer_and_creator() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("both.pdf");
        save_with_info(
            one_page_doc(),
            dictionary! {
                "Producer" => Object::string_literal("Acme Scan 2.0"),
                "Creator" => Object::string_literal("ScanStation"),
            },
            &path,
        );
        assert_eq!(
            read_metadata(&path).unwrap(),
            PdfMetadata {
                producer: Some("Acme Scan 2.0".into()),
                creator: Some("ScanStation".into())
            }
        );
    }

    #[test]
    fn missing_info_gives_none() {
        assert_eq!(
            read_metadata(&fixture("no_info.pdf")).unwrap(),
            PdfMetadata::default()
        );
    }

    #[test]
    fn info_not_a_dictionary_gives_none() {
        assert_eq!(
            read_metadata(&fixture("info_not_dict.pdf")).unwrap(),
            PdfMetadata::default()
        );
    }

    #[test]
    fn missing_one_entry_gives_none_for_it() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("partial.pdf");
        save_with_info(
            one_page_doc(),
            dictionary! { "Creator" => Object::string_literal("Word") },
            &path,
        );
        assert_eq!(
            read_metadata(&path).unwrap(),
            PdfMetadata {
                producer: None,
                creator: Some("Word".into())
            }
        );
    }

    #[test]
    fn decodes_utf16_text() {
        assert_eq!(
            read_metadata(&fixture("producer_utf16.pdf")).unwrap(),
            PdfMetadata {
                producer: Some("Äpfel".into()),
                creator: None
            }
        );
    }

    #[test]
    fn decodes_single_byte_text() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("latin1.pdf");
        save_with_info(
            one_page_doc(),
            dictionary! { "Creator" => Object::String(b"Caf\xe9".to_vec(), StringFormat::Literal) },
            &path,
        );
        assert_eq!(read_metadata(&path).unwrap().creator, Some("Café".into()));
    }

    #[test]
    fn trims_padding_and_blank_is_none() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("padded.pdf");
        save_with_info(
            one_page_doc(),
            dictionary! {
                "Producer" => Object::String(b"  Scan Pro \0".to_vec(), StringFormat::Literal),
                "Creator" => Object::String(b" \0 \0".to_vec(), StringFormat::Literal),
            },
            &path,
        );
        let meta = read_metadata(&path).unwrap();
        assert_eq!(meta.producer, Some("Scan Pro".into()));
        assert!(meta.creator.is_none());
    }

    #[test]
    fn non_string_value_is_none_and_reference_is_followed() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("ref.pdf");
        let mut doc = one_page_doc();
        let producer_id = doc.add_object(Object::string_literal("Ref Producer"));
        save_with_info(
            doc,
            dictionary! { "Producer" => producer_id, "Creator" => "Scanner" },
            &path,
        );
        let meta = read_metadata(&path).unwrap();
        assert_eq!(meta.producer, Some("Ref Producer".into()));
        assert!(meta.creator.is_none());
    }

    #[test]
    fn decodes_utf8_bom_text() {
        assert_eq!(
            read_metadata(&fixture("producer_utf8_bom.pdf")).unwrap(),
            PdfMetadata {
                producer: Some("Scan Ä".into()),
                creator: None
            }
        );
    }

    #[test]
    fn missing_or_broken_file_returns_error() {
        let dir = tempdir().unwrap();
        assert!(read_metadata(&dir.path().join("missing.pdf")).is_err());
        let path = dir.path().join("broken.pdf");
        fs::write(&path, b"this is not a pdf").unwrap();
        assert!(read_metadata(&path).is_err());
    }
}
