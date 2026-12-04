//! A project's context: instructions, files and the client's own customizations,
//! read by every session of the project.

use std::fs;
use std::process::Command;

use specs_core::project_context::{self, ModuleSource};
use specs_core::workspace::Workspace;

fn workspace() -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::new(dir.path());
    ws.create_project("Acme").unwrap();
    (dir, ws)
}

const STUDIO_DATA: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<odoo>
  <record id="field_credit_hold" model="ir.model.fields">
    <field name="name">x_studio_credit_hold</field>
    <field name="model">res.partner</field>
    <field name="ttype">boolean</field>
  </record>
  <record id="partner_acme" model="res.partner">
    <field name="name">Real Customer Ltd</field>
    <field name="email">boss@real-customer.com</field>
  </record>
  <record id="view_partner" model="ir.ui.view">
    <field name="arch" type="xml"><xpath expr="//field[@name='vat']" position="after"><field name="x_studio_credit_hold"/></xpath></field>
  </record>
</odoo>
"#;

fn studio_zip(dir: &std::path::Path) -> std::path::PathBuf {
    let m = dir.join("src/studio_customization");
    fs::create_dir_all(m.join("data")).unwrap();
    fs::write(
        m.join("__manifest__.py"),
        "{'name': 'Studio customizations', 'data': ['data/ir_model_fields.xml']}",
    )
    .unwrap();
    fs::write(m.join("data/ir_model_fields.xml"), STUDIO_DATA).unwrap();
    fs::write(
        m.join("data/res_partner.csv"),
        "id,name\n1,Real Customer Ltd\n",
    )
    .unwrap();
    let zip = dir.join("customizations.zip");
    let ok = Command::new("zip")
        .args(["-qr", zip.to_str().unwrap(), "studio_customization"])
        .current_dir(dir.join("src"))
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        // No zip tool: a folder works the same way.
        return m;
    }
    zip
}

#[test]
fn instructions_are_kept_per_project() {
    let (_d, ws) = workspace();
    assert_eq!(project_context::read(&ws, "Acme").unwrap().instructions, "");
    project_context::set_instructions(&ws, "Acme", "Client sells furniture; one warehouse.")
        .unwrap();
    assert_eq!(
        project_context::read(&ws, "Acme").unwrap().instructions,
        "Client sells furniture; one warehouse."
    );
}

#[test]
fn files_are_added_and_removed() {
    let (d, ws) = workspace();
    let notes = d.path().join("meeting notes.md");
    fs::write(&notes, "They invoice per delivery.").unwrap();
    let f = project_context::add_file(&ws, "Acme", &notes).unwrap();
    assert_eq!(f.name, "meeting notes.md");
    assert_eq!(project_context::read(&ws, "Acme").unwrap().files.len(), 1);
    project_context::remove_file(&ws, "Acme", "meeting notes.md").unwrap();
    assert!(project_context::read(&ws, "Acme").unwrap().files.is_empty());
}

#[test]
fn a_file_type_the_ai_cannot_read_is_refused() {
    let (d, ws) = workspace();
    let exe = d.path().join("tool.exe");
    fs::write(&exe, b"MZ").unwrap();
    assert!(project_context::add_file(&ws, "Acme", &exe).is_err());
}

#[test]
fn a_studio_export_is_imported_without_customer_records() {
    let (d, ws) = workspace();
    let zip = studio_zip(d.path());
    let modules = project_context::import_modules(&ws, "Acme", &zip).unwrap();
    assert_eq!(modules.len(), 1);
    assert_eq!(modules[0].name, "studio_customization");
    assert_eq!(modules[0].source, ModuleSource::Studio);
    let dir = project_context::modules_dir(&ws, "Acme")
        .unwrap()
        .join("studio_customization");
    let xml = fs::read_to_string(dir.join("data/ir_model_fields.xml")).unwrap();
    assert!(xml.contains("x_studio_credit_hold"), "customizations kept");
    assert!(xml.contains("ir.ui.view"), "views kept");
    assert!(
        !xml.contains("Real Customer"),
        "customer records dropped: {xml}"
    );
    assert!(!xml.contains("boss@"), "{xml}");
    assert!(
        !dir.join("data/res_partner.csv").exists(),
        "data files dropped"
    );
    assert_eq!(modules[0].removed_records, 2);
}

#[test]
fn custom_modules_are_found_in_a_folder_and_removed() {
    let (d, ws) = workspace();
    for name in ["acme_sale", "acme_stock"] {
        let m = d.path().join("repo").join(name);
        fs::create_dir_all(m.join("models")).unwrap();
        fs::write(
            m.join("__manifest__.py"),
            "{'name': 'X', 'depends': ['sale']}",
        )
        .unwrap();
        fs::write(m.join("models/sale.py"), "from odoo import models\n").unwrap();
    }
    fs::create_dir_all(d.path().join("repo/.git")).unwrap();
    let modules = project_context::import_modules(&ws, "Acme", &d.path().join("repo")).unwrap();
    let names: Vec<_> = modules.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["acme_sale", "acme_stock"]);
    assert_eq!(modules[0].source, ModuleSource::Module);
    assert_eq!(project_context::read(&ws, "Acme").unwrap().modules.len(), 2);
    project_context::remove_module(&ws, "Acme", "acme_sale").unwrap();
    assert_eq!(project_context::read(&ws, "Acme").unwrap().modules.len(), 1);
}

#[test]
fn a_folder_without_modules_is_refused() {
    let (d, ws) = workspace();
    fs::create_dir_all(d.path().join("empty")).unwrap();
    let err = project_context::import_modules(&ws, "Acme", &d.path().join("empty")).unwrap_err();
    assert!(err.to_string().contains("__manifest__.py"), "{err}");
}

#[test]
fn the_ai_is_told_what_the_project_holds_and_only_then() {
    let (d, ws) = workspace();
    assert_eq!(project_context::prompt(&ws, "Acme"), None, "nothing to say");
    assert_eq!(project_context::prompt(&ws, ""), None, "no project");
    project_context::set_instructions(&ws, "Acme", "Two companies.").unwrap();
    project_context::import_modules(&ws, "Acme", &studio_zip(d.path())).unwrap();
    let text = project_context::prompt(&ws, "Acme").unwrap();
    assert!(text.contains("Two companies."), "{text}");
    assert!(text.contains("studio_customization"), "{text}");
    assert!(
        text.contains(project_context::dir(&ws, "Acme").unwrap().to_str().unwrap()),
        "{text}"
    );
}

#[test]
fn the_context_follows_the_hosting_line_and_the_text_is_unchanged() {
    let msg = specs_core::chat::with_hosting("Draw it", Some("sh"), Some("19.0"));
    let out = specs_core::chat::with_project(&msg, Some("[Project context: X]"));
    assert!(out.starts_with("[Hosting: Odoo.sh, Odoo 19.0."), "{out}");
    assert!(out.contains("]\n[Project context: X]\n\nDraw it"), "{out}");
    assert_eq!(specs_core::chat::with_project(&msg, None), msg);
}
