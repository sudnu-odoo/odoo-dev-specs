//! Files the person attaches to a message, made cheap and safe for the AI.
//!
//! A PDF report becomes a Markdown file with each page's text in its original
//! columns (`pdftotext -layout`), plus a tiny picture of page 1 that shows the
//! layout but not the words; spreadsheets and office documents become text too.
//! Personal data the app recognises is removed from the text. The original
//! document is never kept in the session folder, which the AI reads (see
//! [`attach`] for every kind of file).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use anyhow::{bail, ensure, Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};

/// Folder of the session where attachments are kept, relative to the session.
pub const FOLDER: &str = "attachments";
/// Width of the layout picture: enough to see the blocks, too small to read.
const LAYOUT_WIDTH: u32 = 200;

/// An attached file, as the chat shows it and the AI is told about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Attachment {
    /// The file the person chose, e.g. "quotation.pdf".
    pub name: String,
    /// What is kept for the AI, relative to the session: the text of a document
    /// (e.g. "attachments/quotation.md"), or a picture or code file as it is.
    #[serde(alias = "textFile")]
    pub stored_file: String,
    /// The layout picture, relative to the session.
    pub layout_image: Option<String>,
    pub pages: u32,
    /// How many pieces of personal data were removed.
    pub removed: u32,
    /// Its pages are pictures without text (a scan): only the layout can be used.
    pub scanned: bool,
}

/// Said in every text kept for the AI, so it knows what the placeholders are.
const REDACTED: &str = "Personal data the app recognised is replaced by [email], [phone], \
[amount], [tax id], [bank account] or [number].";

/// Ends the name of a PDF's layout picture, which goes with its text.
pub(crate) const LAYOUT_SUFFIX: &str = "-layout.png";

/// The layout picture of the PDF kept as `<stem>.md`.
pub(crate) fn layout_of(stem: &str) -> String {
    format!("{stem}{LAYOUT_SUFFIX}")
}

impl Attachment {
    /// A file kept as one stored file.
    fn kept(name: &str, stored_file: String, removed: u32) -> Self {
        Self {
            name: name.to_string(),
            stored_file,
            layout_image: None,
            pages: 1,
            removed,
            scanned: false,
        }
    }
}

/// The poppler tools that read PDFs (Ubuntu's poppler-utils).
#[derive(Debug, Clone)]
pub struct PdfTools {
    pub pdftotext: PathBuf,
    pub pdftoppm: PathBuf,
}

impl Default for PdfTools {
    fn default() -> Self {
        Self {
            pdftotext: "pdftotext".into(),
            pdftoppm: "pdftoppm".into(),
        }
    }
}

/// Turn the PDF at `pdf` into the session's attachment files.
///
/// # Errors
/// The file is not a PDF, the PDF tools are missing, or the files cannot be written.
pub fn attach_pdf(session_dir: &Path, pdf: &Path, tools: &PdfTools) -> Result<Attachment> {
    pdf_text(session_dir, pdf, tools)
}

fn pdf_text(session_dir: &Path, pdf: &Path, tools: &PdfTools) -> Result<Attachment> {
    let name = pdf
        .file_name()
        .context("That is not a file.")?
        .to_string_lossy()
        .into_owned();
    ensure!(
        name.to_lowercase().ends_with(".pdf"),
        "Only PDF files can be attached for now."
    );
    let folder = session_dir.join(FOLDER);
    std::fs::create_dir_all(&folder)?;
    let stem = free_name(&folder, &safe_stem(&name), &[".md", LAYOUT_SUFFIX]);

    let text = run(
        &tools.pdftotext,
        &["-layout".as_ref(), pdf.as_os_str(), "-".as_ref()],
    )
    .context("Could not read the PDF's text. Is poppler-utils installed?")?;
    // pdftotext ends every page with a form feed.
    let pages: Vec<&str> = text.trim_end_matches('\u{c}').split('\u{c}').collect();
    let letters: usize = pages
        .iter()
        .map(|p| p.chars().filter(|c| c.is_alphanumeric()).count())
        .sum();
    let scanned = letters < 20 * pages.len();

    let mut removed = 0;
    let mut md = format!(
        "# {name}\n\nA report the person attached ({} page{}), as text in its original columns. \
{REDACTED}\n",
        pages.len(),
        if pages.len() == 1 { "" } else { "s" }
    );
    if scanned {
        md.push_str(
            "\nThis PDF is a scan: its pages are pictures without text. Only the layout \
picture can be used; ask the person what its fields are.\n",
        );
    } else {
        for (i, page) in pages.iter().enumerate() {
            let (clean, n) = redact_with(page);
            removed += n;
            md.push_str(&format!(
                "\n## Page {}\n\n```text\n{}\n```\n",
                i + 1,
                clean.trim_end()
            ));
        }
    }
    let stored_file = format!("{FOLDER}/{stem}.md");
    std::fs::write(session_dir.join(&stored_file), md)?;

    let png = format!("{FOLDER}/{}", layout_of(&stem));
    // pdftoppm adds the extension itself.
    let layout = png.trim_end_matches(".png");
    let layout_image = run(
        &tools.pdftoppm,
        &[
            "-png".as_ref(),
            "-singlefile".as_ref(),
            "-f".as_ref(),
            "1".as_ref(),
            "-l".as_ref(),
            "1".as_ref(),
            "-scale-to".as_ref(),
            LAYOUT_WIDTH.to_string().as_ref(),
            pdf.as_os_str(),
            session_dir.join(layout).as_os_str(),
        ],
    )
    .ok()
    .filter(|_| session_dir.join(&png).is_file())
    .map(|_| png.clone());

    Ok(Attachment {
        name,
        stored_file,
        layout_image,
        pages: pages.len() as u32,
        removed,
        scanned,
    })
}

/// A spreadsheet as text: each sheet as comma-separated lines, personal data
/// removed, with how many items were removed.
fn spreadsheet_text(path: &Path, name: &str) -> Result<(String, u32)> {
    use calamine::{open_workbook_auto, Data, Reader};
    let mut book = open_workbook_auto(path).context("Could not read the spreadsheet.")?;
    let mut md = format!(
        "# {name}\n\nA spreadsheet the person added, each sheet as comma-separated lines. \
{REDACTED}\n"
    );
    let mut removed = 0;
    for sheet in book.sheet_names() {
        let Ok(range) = book.worksheet_range(&sheet) else {
            continue;
        };
        let lines: Vec<String> = range
            .rows()
            .map(|row| {
                row.iter()
                    .map(|c| match c {
                        Data::Empty => String::new(),
                        other => other.to_string().replace(',', " "),
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .collect();
        let (clean, n) = redact_with(&lines.join("\n"));
        removed += n;
        md.push_str(&format!(
            "\n## Sheet {sheet}\n\n```csv\n{}\n```\n",
            clean.trim_end()
        ));
    }
    Ok((md, removed))
}

/// A spreadsheet for the person to read: each sheet as a Markdown table.
/// Nothing is removed: it is shown on this computer only, never sent to the AI.
///
/// # Errors
/// The file is not a spreadsheet calamine can read.
pub fn spreadsheet_tables(path: &Path) -> Result<String> {
    use calamine::{open_workbook_auto, Data, Reader};
    let mut book = open_workbook_auto(path).context("Could not read the spreadsheet.")?;
    let cell = |c: &Data| match c {
        Data::Empty => String::new(),
        other => other.to_string().replace('|', "\\|").replace('\n', " "),
    };
    let sheets = book.sheet_names();
    let mut md = String::new();
    for sheet in &sheets {
        let Ok(range) = book.worksheet_range(sheet) else {
            continue;
        };
        let mut rows = range.rows();
        let Some(head) = rows.next() else {
            continue;
        };
        if sheets.len() > 1 {
            md.push_str(&format!("## {sheet}\n\n"));
        }
        let line = |row: &[Data]| {
            format!(
                "| {} |\n",
                row.iter().map(cell).collect::<Vec<_>>().join(" | ")
            )
        };
        md.push_str(&line(head));
        md.push_str(&format!("|{}\n", " --- |".repeat(head.len())));
        for row in rows {
            md.push_str(&line(row));
        }
        md.push('\n');
    }
    Ok(md)
}

/// Files kept as they are: source code (no personal data to look for, and
/// redacting numbers would change the code). Formats that often carry exported
/// records (xml, html, sql, yml, po) are not here: they are redacted like text.
const CODE: [&str; 12] = [
    "py", "js", "ts", "tsx", "jsx", "css", "scss", "rs", "java", "sh", "svg", "toml",
];
/// Pictures the assistant can look at.
const PICTURES: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];
/// Longest text kept from one file.
const MAX_TEXT: usize = 1_000_000;

/// Attach any file, like Claude Desktop: a PDF, spreadsheet or office document
/// becomes its text, a text file of any kind is kept, both without the personal
/// data the app recognises; code and pictures are kept as they are; any other file
/// is named for the assistant but its bytes are not kept.
pub fn attach(session_dir: &Path, file: &Path, tools: &PdfTools) -> Result<Attachment> {
    attach_with(session_dir, file, tools)
}

/// How a file is kept, from its extension.
enum Kind {
    Pdf,
    Spreadsheet,
    Office,
    Picture,
    /// Read to tell code, other text and unreadable bytes apart.
    Other,
}

impl Kind {
    fn of(ext: &str) -> Self {
        match ext {
            "pdf" => Self::Pdf,
            "xlsx" | "xls" | "xlsm" | "xlsb" | "ods" => Self::Spreadsheet,
            "docx" | "docm" | "pptx" | "odt" | "odp" => Self::Office,
            _ if PICTURES.contains(&ext) => Self::Picture,
            _ => Self::Other,
        }
    }
}

fn attach_with(session_dir: &Path, file: &Path, tools: &PdfTools) -> Result<Attachment> {
    let name = file
        .file_name()
        .context("That is not a file.")?
        .to_string_lossy()
        .into_owned();
    ensure!(file.is_file(), "That is not a file.");
    let ext = file
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let kind = Kind::of(&ext);
    if let Kind::Pdf = kind {
        return pdf_text(session_dir, file, tools);
    }
    let folder = session_dir.join(FOLDER);
    std::fs::create_dir_all(&folder)?;
    // Text made by the app goes to `<stem>.md`; kept files keep the name the
    // person knows.
    let write = |stored: String, text: &str, removed: u32| -> Result<Attachment> {
        let stored_file = format!("{FOLDER}/{stored}");
        std::fs::write(session_dir.join(&stored_file), text)?;
        Ok(Attachment::kept(&name, stored_file, removed))
    };
    let markdown = || format!("{}.md", free_name(&folder, &safe_stem(&name), &[".md"]));
    let as_is = || -> Result<Attachment> {
        let stored_file = format!("{FOLDER}/{}", kept_name(&folder, &name));
        std::fs::copy(file, session_dir.join(&stored_file))
            .with_context(|| format!("copying {name}"))?;
        Ok(Attachment::kept(&name, stored_file, 0))
    };

    match kind {
        Kind::Pdf => unreachable!("handled above"),
        Kind::Spreadsheet => {
            let (text, removed) = spreadsheet_text(file, &name)?;
            return write(markdown(), &text, removed);
        }
        Kind::Office => {
            if let Some(text) = office_text(file, &ext) {
                let (clean, removed) = redact_with(&text);
                let md = format!(
                    "# {name}\n\nA document the person attached, as text. {REDACTED}\n\n{}\n",
                    clean.trim()
                );
                return write(markdown(), &md, removed);
            }
        }
        Kind::Picture => return as_is(),
        Kind::Other => {}
    }
    let bytes = std::fs::read(file).with_context(|| format!("reading {name}"))?;
    let text = (!bytes[..bytes.len().min(8192)].contains(&0))
        .then(|| String::from_utf8(bytes.clone()).ok())
        .flatten();
    match text {
        Some(_) if CODE.contains(&ext.as_str()) => as_is(),
        Some(mut text) => {
            if text.len() > MAX_TEXT {
                let mut end = MAX_TEXT;
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                text.truncate(end);
                text.push_str("\n[… the rest of the file is left out]");
            }
            let (clean, removed) = redact_with(&text);
            write(kept_name(&folder, &name), &clean, removed)
        }
        None => write(
            markdown(),
            &format!(
                "# {name}\n\nA file the person attached ({} KB) that the app cannot read; its \
content is not kept. Ask the person what it holds if it matters.\n",
                bytes.len().div_ceil(1024)
            ),
            0,
        ),
    }
}

/// Copy `file` into `dir`'s attachments folder byte for byte, under its own name
/// (made free if taken). Returns the stored name.
pub fn keep(dir: &Path, file: &Path) -> Result<String> {
    let name = file
        .file_name()
        .context("That is not a file.")?
        .to_string_lossy()
        .into_owned();
    ensure!(file.is_file(), "That is not a file.");
    let folder = dir.join(FOLDER);
    std::fs::create_dir_all(&folder)?;
    let stored = kept_name(&folder, &name);
    std::fs::copy(file, folder.join(&stored)).with_context(|| format!("copying {name}"))?;
    Ok(stored)
}

/// `name` made safe and free in `folder`, its extension kept.
fn kept_name(folder: &Path, name: &str) -> String {
    let name = name.replace(['/', '\\'], "_");
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => {
            format!("{}.{ext}", free_name(folder, stem, &[&format!(".{ext}")]))
        }
        _ => free_name(folder, &name, &[""]),
    }
}

/// The text of a Word, PowerPoint or LibreOffice document, one paragraph a line.
fn office_text(file: &Path, ext: &str) -> Option<String> {
    let parts: &[&str] = match ext {
        "docx" | "docm" => &["word/document.xml"],
        "pptx" => &["ppt/slides/slide*.xml"],
        "odt" | "odp" => &["content.xml"],
        _ => return None,
    };
    let mut args: Vec<&std::ffi::OsStr> = vec!["-p".as_ref(), file.as_os_str()];
    args.extend(parts.iter().map(|p| std::ffi::OsStr::new(*p)));
    let xml = run(Path::new("unzip"), &args).ok()?;
    static TAG: OnceLock<Regex> = OnceLock::new();
    static BREAK: OnceLock<Regex> = OnceLock::new();
    let breaks = BREAK.get_or_init(|| {
        Regex::new(r"</(w|a|text):p>|<(w:br|text:line-break)[^>]*/>|</text:h>").unwrap()
    });
    let tag = TAG.get_or_init(|| Regex::new(r"<[^>]+>").unwrap());
    let text = breaks.replace_all(&xml, "\n");
    let text = text.replace("<w:tab/>", "\t");
    let text = tag
        .replace_all(&text, "")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    Some(lines.join("\n"))
}

/// The message as typed, followed by what the AI is told about its attachments.
pub fn with_mention(text: &str, attachments: &[Attachment]) -> String {
    if attachments.is_empty() {
        text.to_string()
    } else {
        format!("{text}\n\n{}", mention(attachments))
    }
}

/// What the AI is told about the attachments of a message: PDF reports (to map
/// onto Odoo's reports, see the guide) apart from other files.
pub fn mention(attachments: &[Attachment]) -> String {
    let is_report = |a: &&Attachment| a.name.to_lowercase().ends_with(".pdf");
    let reports: Vec<String> = attachments
        .iter()
        .filter(is_report)
        .map(|a| {
            let layout = a
                .layout_image
                .as_ref()
                .map(|p| format!("; its layout (page 1, words unreadable on purpose): {p}"))
                .unwrap_or_default();
            format!("- {}: the text is in {}{layout}", a.name, a.stored_file)
        })
        .collect();
    let files: Vec<String> = attachments
        .iter()
        .filter(|a| !is_report(a))
        .map(|a| format!("- {}: {}", a.name, a.stored_file))
        .collect();
    let mut parts = vec![];
    if !reports.is_empty() {
        parts.push(format!(
            "[Attached reports, personal data removed:\n{}]",
            reports.join("\n")
        ));
    }
    if !files.is_empty() {
        parts.push(format!(
            "[Attached files, personal data removed from their text (read one when the question needs it):\n{}]",
            files.join("\n")
        ));
    }
    parts.join("\n")
}

/// Remove the personal data the app can recognise. Returns the text and how many
/// pieces were removed. Labels, dates and the columns stay, so the report's layout
/// can still be mapped.
pub fn redact(text: &str) -> (String, u32) {
    redact_with(text)
}

fn redact_with(text: &str) -> (String, u32) {
    static RULES: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    let rules = RULES.get_or_init(|| {
        [
            (r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}", "[email]"),
            // Tax / VAT numbers like BE0477472701 or US12345675.
            (r"\b[A-Z]{2} ?\d{8,12}\b", "[tax id]"),
            // IBAN: country, check digits, then groups.
            (
                r"\b[A-Z]{2}\d{2}(?: ?[A-Z0-9]{4}){2,7}(?: ?[A-Z0-9]{1,4})?\b",
                "[bank account]",
            ),
            // Other long numbers (accounts, references of people).
            (r"\b\d{8,}\b", "[number]"),
            // Amounts with a currency, or with decimals / thousands separators.
            (
                r"(?:[$€£¥₹]|\b(?:Rp|IDR|USD|EUR)\b\.?) ?\d[\d.,]*",
                "[amount]",
            ),
            (r"\b\d{1,3}(?:[.,]\d{3})+(?:[.,]\d{1,2})?\b", "[amount]"),
            (r"\b\d+[.,]\d{2}\b", "[amount]"),
            // Phones: +32 2 290 34 90, (555) 123-4567, 0812-3456-7890. Each group is
            // separated by one space, dot or dash, so "S00002" or a column of
            // numbers is never taken for one.
            (
                r"(?:\+\d{1,3}[ .-]?\(?\d{1,4}\)?|\(\d{2,4}\)|\b\d{2,4})(?:[ .-]\d{2,4}){2,4}\b",
                "[phone]",
            ),
        ]
        .into_iter()
        .map(|(re, by)| (Regex::new(re).expect("valid pattern"), by))
        .collect()
    });
    let mut out = text.to_string();
    let mut count = 0;
    for (re, by) in rules {
        let mut n = 0;
        out = re
            .replace_all(&out, |_: &regex::Captures| {
                n += 1;
                by
            })
            .into_owned();
        count += n;
    }
    (out, count)
}

/// `stem`, or `stem-2`, `stem-3`...: the first for which no `stem + suffix` is in
/// `folder` yet, so an attachment never replaces one an older message points at.
fn free_name(folder: &Path, stem: &str, suffixes: &[&str]) -> String {
    (1..)
        .map(|n| match n {
            1 => stem.to_string(),
            n => format!("{stem}-{n}"),
        })
        .find(|candidate| {
            suffixes
                .iter()
                .all(|suffix| !folder.join(format!("{candidate}{suffix}")).exists())
        })
        .expect("an unbounded range always finds a free name")
}

/// A file name the session folder can hold: letters, digits, - and _.
fn safe_stem(name: &str) -> String {
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    let clean: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let clean = clean.trim_matches('-');
    if clean.is_empty() {
        "attachment".into()
    } else {
        clean.chars().take(60).collect()
    }
}

/// The first page of `pdf` as a PNG `width` pixels wide.
///
/// # Errors
/// pdftoppm is missing or cannot read the file.
pub fn pdf_thumbnail(pdf: &Path, tools: &PdfTools, width: u32) -> Result<Vec<u8>> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("page");
    run(
        &tools.pdftoppm,
        &[
            "-png".as_ref(),
            "-singlefile".as_ref(),
            "-f".as_ref(),
            "1".as_ref(),
            "-l".as_ref(),
            "1".as_ref(),
            "-scale-to-x".as_ref(),
            width.to_string().as_ref(),
            "-scale-to-y".as_ref(),
            "-1".as_ref(),
            pdf.as_os_str(),
            root.as_os_str(),
        ],
    )?;
    Ok(std::fs::read(root.with_extension("png"))?)
}

fn run(program: &Path, args: &[&std::ffi::OsStr]) -> Result<String> {
    // A program written a moment ago can be "busy" (ETXTBSY) while another process
    // starts: wait a little and try again rather than call it missing.
    const TEXT_FILE_BUSY: i32 = 26;
    let mut tries = 0;
    let out = loop {
        match Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .output()
        {
            Err(e) if e.raw_os_error() == Some(TEXT_FILE_BUSY) && tries < 20 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            other => break other,
        }
    }
    .with_context(|| format!("{} is not installed.", program.display()))?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    const QUOTATION: &str = "\
Deco Addict                                   Quotation # S00002
Contact: Ana Sousa  ana.sousa@example.com  Phone: +32 2 290 34 90
VAT: BE0477472701           IBAN BE71 0961 2345 6769
Quotation Date   Expiration     Salesperson
10/20/2026       11/19/2026     Mitchell Admin
Description              Quantity   Unit Price   Taxes   Amount
Office Chair                  3.00       295.00     15%   $ 885.00
Desk                          1.00     1,200.50     15%   1.200,50 €
                                        Total             Rp 1.250.000
Reference 1234567890";

    #[test]
    fn personal_data_goes_and_the_report_shape_stays() {
        let (clean, n) = redact(QUOTATION);
        for gone in [
            "ana.sousa@example.com",
            "+32",
            "290 34 90",
            "BE0477472701",
            "BE71 0961",
            "885.00",
            "1,200.50",
            "1.200,50",
            "1.250.000",
            "1234567890",
            "295.00",
        ] {
            assert!(!clean.contains(gone), "{gone} is still in:\n{clean}");
        }
        for kept in [
            "Quotation # S00002",
            "Quotation Date   Expiration     Salesperson",
            "10/20/2026",
            "Description              Quantity   Unit Price   Taxes   Amount",
            "15%",
            "Total",
        ] {
            assert!(clean.contains(kept), "{kept} was lost:\n{clean}");
        }
        assert!(n >= 10, "{n} removed:\n{clean}");
        assert!(
            clean.contains("VAT: [tax id]") && clean.contains("IBAN [bank account]"),
            "{clean}"
        );
        assert!(clean.contains("Reference [number]"), "{clean}");
    }

    #[test]
    fn names_are_left_for_the_person_to_remove() {
        // No rule can tell a person's name from a product's: the reminder covers it.
        let (clean, _) = redact("Customer: Deco Addict");
        assert_eq!(clean, "Customer: Deco Addict");
    }

    fn fake(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn tools(dir: &Path, text: &str) -> PdfTools {
        PdfTools {
            pdftotext: fake(dir, "pdftotext", &format!("printf '{text}'")),
            // Writes <prefix>.png, the last argument.
            pdftoppm: fake(
                dir,
                "pdftoppm",
                "for last; do :; done; printf 'PNG' > \"$last.png\"",
            ),
        }
    }

    #[test]
    fn a_pdf_thumbnail_is_its_first_page_as_png() {
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("a.pdf");
        std::fs::write(&pdf, "%PDF").unwrap();
        let png = pdf_thumbnail(&pdf, &tools(dir.path(), ""), 320).unwrap();
        assert_eq!(png, b"PNG");
    }

    #[test]
    fn a_pdf_becomes_markdown_and_a_layout_picture_and_is_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let session = dir.path().join("session");
        std::fs::create_dir_all(&session).unwrap();
        let pdf = dir.path().join("Client quotation (v2).pdf");
        std::fs::write(&pdf, "%PDF").unwrap();
        let tools = tools(
            dir.path(),
            "Quotation # S00002\\nMail: a@b.co\\n\\fPage two terms and conditions text\\n\\f",
        );
        let a = attach_pdf(&session, &pdf, &tools).unwrap();
        assert_eq!(a.name, "Client quotation (v2).pdf");
        assert_eq!(a.stored_file, "attachments/Client-quotation--v2.md");
        assert_eq!(
            a.layout_image.as_deref(),
            Some("attachments/Client-quotation--v2-layout.png")
        );
        assert_eq!((a.pages, a.removed, a.scanned), (2, 1, false));
        let md = std::fs::read_to_string(session.join(&a.stored_file)).unwrap();
        assert!(
            md.contains("## Page 2") && md.contains("[email]") && !md.contains("a@b.co"),
            "{md}"
        );
        // Only the cleaned files are in the session: never the PDF itself.
        let files: Vec<String> = std::fs::read_dir(session.join(FOLDER))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(files.iter().all(|f| !f.ends_with(".pdf")), "{files:?}");
        assert!(mention(&[a]).contains("attachments/Client-quotation--v2.md"));
    }

    #[test]
    fn a_scan_is_told_apart() {
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("scan.pdf");
        std::fs::write(&pdf, "%PDF").unwrap();
        let a = attach_pdf(dir.path(), &pdf, &tools(dir.path(), "\\n \\n\\f")).unwrap();
        assert!(a.scanned);
        let md = std::fs::read_to_string(dir.path().join(&a.stored_file)).unwrap();
        assert!(md.contains("This PDF is a scan"), "{md}");
    }

    #[test]
    fn only_pdfs_are_taken_and_missing_tools_are_explained() {
        let dir = tempfile::tempdir().unwrap();
        let doc = dir.path().join("notes.docx");
        std::fs::write(&doc, "x").unwrap();
        let err = attach_pdf(dir.path(), &doc, &PdfTools::default()).unwrap_err();
        assert!(err.to_string().contains("Only PDF"), "{err}");
        let pdf = dir.path().join("a.pdf");
        std::fs::write(&pdf, "%PDF").unwrap();
        let none = PdfTools {
            pdftotext: "/nonexistent/pdftotext".into(),
            pdftoppm: "/nonexistent/pdftoppm".into(),
        };
        let err = attach_pdf(dir.path(), &pdf, &none).unwrap_err();
        assert!(format!("{err:#}").contains("poppler-utils"), "{err:#}");
    }
}
