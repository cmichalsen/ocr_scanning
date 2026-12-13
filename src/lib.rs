//! pdf-triage sorts PDF pages into buckets before OCR.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

/// One row of the JSONL output: everything known about a single page.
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
pub fn write_jsonl(records: &[PageRecord], path: &Path) -> std::io::Result<()> {
    // File::create truncates an existing file or fails if the parent folder is missing.
    let file = File::create(path)?;
    // BufWriter buffers writes for speed; flush() pushes them to disk before we return.
    let mut writer = BufWriter::new(file);
    for record in records {
        // to_writer serialises the record as one JSON object; ? converts serde errors to io::Error.
        serde_json::to_writer(&mut writer, record)?;
        // Each line ends with a newline so the file is valid JSON Lines.
        writer.write_all(b"\n")?;
    }
    // flush() ensures all buffered bytes reach the file; without it a write error could be lost.
    writer.flush()
}