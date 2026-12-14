//! Writes the small PDF fixtures used by the read_metadata tests into tests/fixtures/.
//! Run with `cargo run --example make_fixtures`. Running it again overwrites the files
//! with the same content, because lopdf adds no dates or random ids.

use std::error::Error;
use std::fs;
use std::path::Path;

use lopdf::{Document, Object, StringFormat, dictionary};

// `Box<dyn Error>` lets `?` pass on both `std::io::Error` and `lopdf::Error`.
fn main() -> Result<(), Box<dyn Error>> {
    // env! reads CARGO_MANIFEST_DIR when compiling: the folder that holds Cargo.toml.
    // So the files land in the repo, whatever folder you run the command from.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures");
    fs::create_dir_all(&dir)?;

    // Each entry: file name, and the object the trailer's /Info points to (None = no /Info).
    let fixtures: [(&str, Option<Object>); 4] = [
        (
            "producer_utf8_bom.pdf",
            // EF BB BF is the UTF-8 byte-order mark; C3 84 is "Ä" in UTF-8.
            Some(Object::Dictionary(dictionary! {
                "Producer" => Object::String(
                    b"\xEF\xBB\xBFScan \xC3\x84".to_vec(),
                    StringFormat::Literal,
                ),
            })),
        ),
        (
            "producer_utf16.pdf",
            // FE FF marks UTF-16 big-endian; then two bytes per letter: "Äpfel".
            Some(Object::Dictionary(dictionary! {
                "Producer" => Object::String(
                    vec![0xFE, 0xFF, 0x00, 0xC4, 0x00, 0x70, 0x00, 0x66, 0x00, 0x65, 0x00, 0x6C],
                    StringFormat::Hexadecimal,
                ),
            })),
        ),
        ("no_info.pdf", None),
        (
            "info_not_dict.pdf",
            // /Info points to a string object instead of a dictionary.
            Some(Object::string_literal("not a dictionary")),
        ),
    ];

    // Looping over an array by value moves each (name, info) pair out of it.
    for (name, info) in fixtures {
        let path = dir.join(name);
        // save needs a mutable Document; a temporary value can be borrowed mutably too.
        one_page_pdf(info).save(&path)?;
        println!("wrote {}", path.display());
    }
    Ok(())
}

/// Builds a minimal valid one-page PDF. When `info` is `Some`, it is stored as its
/// own object and the trailer's `/Info` entry points to it.
fn one_page_pdf(info: Option<Object>) -> Document {
    let mut doc = Document::with_version("1.5");
    // Reserve the Pages id first, because the Page must name its Parent before Pages exists.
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
    // `if let Some(x)` runs the block only when there is a value.
    if let Some(info) = info {
        let info_id = doc.add_object(info);
        doc.trailer.set("Info", info_id);
    }
    doc
}
