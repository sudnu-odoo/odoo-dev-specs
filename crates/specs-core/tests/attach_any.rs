//! Any file can be attached, like in Claude Desktop: what the assistant can read is
//! kept as text without personal data, pictures as they are, the rest is named.

use std::fs;
use std::path::Path;
use std::process::Command;

use specs_core::attachments::{attach, PdfTools};

fn attach_here(dir: &Path, file: &Path) -> (specs_core::attachments::Attachment, String) {
    let a = attach(dir, file, &PdfTools::default()).unwrap();
    let text = fs::read_to_string(dir.join(&a.stored_file)).unwrap_or_default();
    (a, text)
}

#[test]
fn a_text_file_of_any_kind_is_kept_without_personal_data() {
    let d = tempfile::tempdir().unwrap();
    let mail = d.path().join("from the client.eml");
    fs::write(
        &mail,
        "Hi, call me on +32 475 12 34 56 or boss@client.com\nWe need approvals.",
    )
    .unwrap();
    let (a, text) = attach_here(d.path(), &mail);
    assert_eq!(a.name, "from the client.eml");
    assert!(
        a.stored_file.starts_with("attachments/"),
        "{}",
        a.stored_file
    );
    assert!(text.contains("We need approvals."), "{text}");
    assert!(
        !text.contains("boss@client.com") && !text.contains("475 12"),
        "{text}"
    );
}

#[test]
fn code_is_kept_as_it_is() {
    let d = tempfile::tempdir().unwrap();
    let py = d.path().join("sale.py");
    fs::write(&py, "amount = 1250.00\n").unwrap();
    let (a, text) = attach_here(d.path(), &py);
    assert_eq!(a.stored_file, "attachments/sale.py");
    assert_eq!(text, "amount = 1250.00\n");
}

#[test]
fn a_spreadsheet_becomes_text_per_sheet() {
    let d = tempfile::tempdir().unwrap();
    let xlsx = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/prices.xlsx");
    let (a, text) = attach_here(d.path(), &xlsx);
    assert_eq!(a.stored_file, "attachments/prices.md");
    assert!(
        text.starts_with("# prices.xlsx") && text.contains("## Sheet Prices"),
        "{text}"
    );
    assert!(!text.contains("buyer@client.com"), "{text}");
    assert!(a.removed > 0, "the removed count reaches the person");
}

#[test]
fn data_exports_in_code_formats_are_redacted() {
    let d = tempfile::tempdir().unwrap();
    for (name, body) in [
        (
            "dump.sql",
            "INSERT INTO res_partner VALUES ('boss@client.com', '+32 475 12 34 56');\n",
        ),
        (
            "partners.xml",
            "<record><field name=\"email\">boss@client.com</field></record>\n",
        ),
        ("data.yml", "email: boss@client.com\n"),
    ] {
        let file = d.path().join(name);
        fs::write(&file, body).unwrap();
        let (a, text) = attach_here(d.path(), &file);
        assert!(!text.contains("boss@client.com"), "{name}: {text}");
        assert!(a.removed > 0, "{name}");
    }
}

#[test]
fn a_word_document_becomes_text_without_personal_data() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("docx/word");
    fs::create_dir_all(&src).unwrap();
    fs::write(
        src.join("document.xml"),
        r#"<w:document><w:body><w:p><w:r><w:t>Approval rules</w:t></w:r></w:p><w:p><w:r><w:t>Ask anna@client.com</w:t></w:r></w:p></w:body></w:document>"#,
    )
    .unwrap();
    let docx = d.path().join("rules.docx");
    let zipped = Command::new("zip")
        .args(["-qr", docx.to_str().unwrap(), "word"])
        .current_dir(d.path().join("docx"))
        .status()
        .is_ok_and(|s| s.success());
    if !zipped {
        eprintln!("zip is not installed: skipped");
        return;
    }
    let session = d.path().join("s");
    let (a, text) = attach_here(&session, &docx);
    assert_eq!(a.stored_file, "attachments/rules.md");
    assert!(text.starts_with("# rules.docx"), "{text}");
    assert!(
        text.contains("Approval rules\n") && text.contains("Ask [email]"),
        "{text}"
    );
}

#[test]
fn a_picture_is_kept_as_it_is() {
    let d = tempfile::tempdir().unwrap();
    let png = d.path().join("screen.png");
    fs::write(&png, b"\x89PNG\r\n\x1a\nxxxx").unwrap();
    let (a, _) = attach_here(&d.path().join("s"), &png);
    assert_eq!(a.stored_file, "attachments/screen.png");
    assert!(d.path().join("s/attachments/screen.png").is_file());
}

#[test]
fn any_other_file_is_accepted_and_named_but_not_kept() {
    let d = tempfile::tempdir().unwrap();
    let bin = d.path().join("backup.dump");
    fs::write(&bin, [0u8, 159, 146, 150, 0, 1, 2]).unwrap();
    let session = d.path().join("s");
    let (a, text) = attach_here(&session, &bin);
    assert!(
        text.contains("backup.dump") && text.contains("cannot"),
        "{text}"
    );
    assert!(
        !session.join("attachments/backup.dump").exists(),
        "its bytes stay out"
    );
    assert_eq!(a.name, "backup.dump");
}

#[test]
fn a_project_document_keeps_its_amounts_but_not_personal_data() {
    let d = tempfile::tempdir().unwrap();
    let policy = d.path().join("policy.txt");
    fs::write(
        &policy,
        "Offers above 50,000 need the Director (director@client.com).",
    )
    .unwrap();
    let kept = specs_core::attachments::attach_document(
        &d.path().join("p"),
        &policy,
        &PdfTools::default(),
    )
    .unwrap();
    let text = fs::read_to_string(d.path().join("p").join(&kept.stored_file)).unwrap();
    assert!(
        text.contains("50,000") && !text.contains("director@"),
        "{text}"
    );
    // Attached to a message (a client's quotation...), amounts are still hidden.
    let (_, text) = attach_here(&d.path().join("s"), &policy);
    assert!(!text.contains("50,000"), "{text}");
}

#[test]
fn attaching_files_with_the_same_name_keeps_each_one() {
    let d = tempfile::tempdir().unwrap();
    let session = d.path().join("s");
    let first = d.path().join("v1/notes.txt");
    let second = d.path().join("v2/notes.txt");
    fs::create_dir_all(first.parent().unwrap()).unwrap();
    fs::create_dir_all(second.parent().unwrap()).unwrap();
    fs::write(&first, "First version").unwrap();
    fs::write(&second, "Second version").unwrap();
    let (a, _) = attach_here(&session, &first);
    let (b, text) = attach_here(&session, &second);
    assert_ne!(a.stored_file, b.stored_file);
    assert_eq!(text, "Second version");
    assert_eq!(
        fs::read_to_string(session.join(&a.stored_file)).unwrap(),
        "First version",
        "an older message still points at its own file"
    );

    // Different files that both become text: report.dump -> report.md, report.xlsx -> report.md.
    let dump = d.path().join("report.dump");
    fs::write(&dump, [0u8, 1, 2]).unwrap();
    let xlsx = d.path().join("report.xlsx");
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/prices.xlsx"),
        &xlsx,
    )
    .unwrap();
    let (c, _) = attach_here(&session, &dump);
    let (e, _) = attach_here(&session, &xlsx);
    assert_ne!(c.stored_file, e.stored_file);
    assert!(fs::read_to_string(session.join(&c.stored_file))
        .unwrap()
        .contains("report.dump"));
}
