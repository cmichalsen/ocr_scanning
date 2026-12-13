//! pdf-triage sorts PDF pages into buckets before OCR.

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