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
fn any_file_can_be_added_like_in_claude_desktop() {
    let (d, ws) = workspace();
    let exe = d.path().join("tool.exe");
    fs::write(&exe, [b'M', b'Z', 0, 0, 144]).unwrap();
    let f = project_context::add_file(&ws, "Acme", &exe).unwrap();
    let o = project_context::overview(&ws, "Acme").unwrap();
    assert_eq!(o.files[0].shown, "tool.exe", "{f:?}");
}

#[test]
fn a_studio_export_is_imported_without_customer_records() {
    let (d, ws) = workspace();
    let zip = studio_zip(d.path());
    let modules = project_context::import_studio(&ws, "Acme", &zip).unwrap();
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
    assert!(
        !project_context::prompt(&ws, "Acme")
            .unwrap()
            .unwrap()
            .contains("Instructions"),
        "nothing but the memory"
    );
    assert_eq!(
        project_context::prompt(&ws, "").unwrap(),
        None,
        "no project"
    );
    project_context::set_instructions(&ws, "Acme", "Two companies.").unwrap();
    project_context::import_studio(&ws, "Acme", &studio_zip(d.path())).unwrap();
    let text = project_context::prompt(&ws, "Acme").unwrap().unwrap();
    assert!(text.contains("Two companies."), "{text}");
    assert!(text.contains("studio_customization"), "{text}");
    assert!(
        text.contains(project_context::dir(&ws, "Acme").unwrap().to_str().unwrap()),
        "{text}"
    );
}

#[test]
fn the_context_follows_the_hosting_line_and_the_text_is_unchanged() {
    let mut prompt = specs_core::chat::Prompt {
        hosting: Some(specs_core::workspace::Hosting::Sh),
        version: Some("19.0"),
        project: Some("[Project context: X]"),
        text: "Draw it",
    };
    let out = prompt.render();
    assert!(out.starts_with("[Hosting: Odoo.sh, Odoo 19.0."), "{out}");
    assert!(out.contains("]\n[Project context: X]\n\nDraw it"), "{out}");
    prompt.project = None;
    assert!(prompt.render().ends_with(".]\n\nDraw it"));
}

#[test]
fn the_overview_lists_every_drawing_and_every_file_of_the_project() {
    let (d, ws) = workspace();
    let a = ws
        .create_session("Acme", "Approvals", specs_core::providers::Provider::Claude)
        .unwrap();
    let b = ws
        .create_session("Acme", "Empty one", specs_core::providers::Provider::Claude)
        .unwrap();
    let _ = b;
    ws.write_scene(
        &a.id,
        r#"{"type":"excalidraw","version":2,"elements":[{"id":"1","type":"rectangle","isDeleted":false},{"id":"2","type":"text","isDeleted":true}],"appState":{},"files":{}}"#,
    )
    .unwrap();
    let att = ws.session_dir(&a.id).unwrap().join("attachments");
    fs::create_dir_all(&att).unwrap();
    fs::write(att.join("quotation.md"), "# quotation.pdf\n\nA report…").unwrap();
    fs::write(att.join("quotation-layout.png"), b"png").unwrap();
    let notes = d.path().join("kickoff.md");
    fs::write(&notes, "Kickoff").unwrap();
    project_context::add_file(&ws, "Acme", &notes).unwrap();

    let o = project_context::overview(&ws, "Acme").unwrap();
    assert_eq!(o.drawings.len(), 1, "an empty diagram is not a drawing");
    assert_eq!(o.drawings[0].title, "Approvals");
    assert_eq!(o.drawings[0].elements, 1, "deleted elements do not count");
    let files: Vec<_> = o
        .files
        .iter()
        .map(|f| (f.shown.as_str(), f.session_title.as_deref()))
        .collect();
    assert_eq!(
        files,
        [("kickoff.md", None), ("quotation.pdf", Some("Approvals"))]
    );

    let text = project_context::open_file(&ws, "Acme", Some(&a.id), "quotation.md").unwrap();
    assert!(text.text.unwrap().contains("A report"));
    let own = project_context::open_file(&ws, "Acme", None, "kickoff.md").unwrap();
    assert_eq!(own.text.as_deref(), Some("Kickoff"));
    assert!(project_context::open_file(&ws, "Acme", None, "../../etc/passwd").is_err());
}

#[test]
fn a_spreadsheet_is_kept_as_text_per_sheet_with_personal_data_removed() {
    let (_d, ws) = workspace();
    let xlsx = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/prices.xlsx");
    let f = project_context::add_file(&ws, "Acme", &xlsx).unwrap();
    assert_eq!(f.name, "prices.md");
    let text = project_context::open_file(&ws, "Acme", None, "prices.md")
        .unwrap()
        .text
        .unwrap();
    assert!(text.starts_with("# prices.xlsx"), "{text}");
    assert!(
        text.contains("## Sheet Prices") && text.contains("## Sheet Notes"),
        "{text}"
    );
    assert!(text.contains("Chair"), "{text}");
    assert!(!text.contains("buyer@client.com"), "{text}");
    let o = project_context::overview(&ws, "Acme").unwrap();
    assert_eq!(o.files[0].shown, "prices.xlsx");
}

fn custom_repo(dir: &std::path::Path, names: &[&str]) -> std::path::PathBuf {
    let repo = dir.join("repo");
    for name in names {
        let m = repo.join(name);
        fs::create_dir_all(&m).unwrap();
        fs::write(m.join("__manifest__.py"), "{'name': 'X'}").unwrap();
    }
    repo
}

#[test]
fn a_new_studio_export_replaces_the_old_one_and_keeps_the_modules() {
    let (d, ws) = workspace();
    project_context::import_modules(&ws, "Acme", &custom_repo(d.path(), &["acme_sale"])).unwrap();
    project_context::import_studio(&ws, "Acme", &studio_zip(d.path())).unwrap();
    // A later export, under another module name, replaces the first.
    let other = d.path().join("other/studio_customization_v2");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("__manifest__.py"), "{'name': 'Studio'}").unwrap();
    let mods = project_context::import_studio(&ws, "Acme", &other).unwrap();
    assert_eq!(mods.len(), 1);
    let ctx = project_context::read(&ws, "Acme").unwrap();
    let names: Vec<_> = ctx
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m.source))
        .collect();
    assert_eq!(
        names,
        [
            ("acme_sale", ModuleSource::Module),
            ("studio_customization_v2", ModuleSource::Studio)
        ]
    );
}

#[test]
fn custom_modules_remember_where_they_came_from_even_without_python() {
    let (d, ws) = workspace();
    let repo = custom_repo(d.path(), &["acme_report"]);
    let mods = project_context::import_modules(&ws, "Acme", &repo).unwrap();
    assert_eq!(mods[0].source, ModuleSource::Module, "picked as a module");
    let path = repo.join("acme_report").display().to_string();
    assert_eq!(mods[0].path.as_deref(), Some(path.as_str()));
    let ctx = project_context::read(&ws, "Acme").unwrap();
    assert_eq!(ctx.modules[0].path.as_deref(), Some(path.as_str()));
}

#[test]
fn each_project_has_its_own_memory_the_ai_may_write() {
    let (_d, ws) = workspace();
    ws.create_project("Other").unwrap();
    assert_eq!(project_context::read(&ws, "Acme").unwrap().memory, "");
    project_context::set_memory(&ws, "Acme", "- They call quotations 'offers'.").unwrap();
    assert_eq!(
        project_context::read(&ws, "Acme").unwrap().memory,
        "- They call quotations 'offers'."
    );
    assert_eq!(project_context::read(&ws, "Other").unwrap().memory, "");
    let file = project_context::memory_file(&ws, "Acme").unwrap();
    let text = project_context::prompt(&ws, "Acme").unwrap().unwrap();
    assert!(text.contains("'offers'"), "{text}");
    assert!(
        text.contains(file.to_str().unwrap()),
        "where to add to it: {text}"
    );
}

#[test]
fn a_folder_of_modules_is_linked_not_copied_and_each_module_can_be_left_out() {
    let (d, ws) = workspace();
    let repo = custom_repo(d.path(), &["telbix_barcode", "telbix_mrp"]);
    let folder = project_context::add_module_folder(&ws, "Acme", &repo).unwrap();
    assert_eq!(folder.path, repo.display().to_string());
    assert_eq!(folder.modules, ["telbix_barcode", "telbix_mrp"]);
    // A module added to the repository later is seen.
    let late = repo.join("telbix_sale");
    fs::create_dir_all(&late).unwrap();
    fs::write(late.join("__manifest__.py"), "{}").unwrap();
    let ctx = project_context::read(&ws, "Acme").unwrap();
    assert_eq!(
        ctx.module_folders[0].modules,
        ["telbix_barcode", "telbix_mrp", "telbix_sale"]
    );
    project_context::leave_out_module(&ws, "Acme", &folder.path, "telbix_mrp").unwrap();
    let ctx = project_context::read(&ws, "Acme").unwrap();
    assert_eq!(
        ctx.module_folders[0].modules,
        ["telbix_barcode", "telbix_sale"]
    );
    assert!(
        repo.join("telbix_mrp").is_dir(),
        "never deleted from the disk"
    );
    project_context::remove_module_folder(&ws, "Acme", &folder.path).unwrap();
    assert!(project_context::read(&ws, "Acme")
        .unwrap()
        .module_folders
        .is_empty());
}

#[test]
fn a_folder_without_modules_cannot_be_linked() {
    let (d, ws) = workspace();
    fs::create_dir_all(d.path().join("empty")).unwrap();
    assert!(project_context::add_module_folder(&ws, "Acme", &d.path().join("empty")).is_err());
}

#[test]
fn modules_are_installed_from_a_copy_without_customer_records() {
    let (d, ws) = workspace();
    let repo = d.path().join("repo");
    let m = repo.join("acme_partner");
    fs::create_dir_all(m.join("data")).unwrap();
    fs::write(m.join("__manifest__.py"), "{'name': 'X'}").unwrap();
    fs::write(m.join("data/data.xml"), STUDIO_DATA).unwrap();
    project_context::add_module_folder(&ws, "Acme", &repo).unwrap();
    assert!(project_context::sync_addons(&ws, "Acme")
        .unwrap()
        .is_empty());
    let addons = project_context::addons(&ws, "Acme").unwrap();
    assert_eq!(addons.modules, ["acme_partner"]);
    let copy = addons
        .folders
        .iter()
        .map(|f| f.join("acme_partner/data/data.xml"))
        .find(|p| p.is_file())
        .expect("a copy on the addons path");
    let xml = fs::read_to_string(copy).unwrap();
    assert!(
        xml.contains("x_studio_credit_hold") && !xml.contains("Real Customer"),
        "{xml}"
    );
    assert!(
        !addons.folders.contains(&repo),
        "never the client's folder itself"
    );
}

#[test]
fn a_project_has_several_databases() {
    let (_d, ws) = workspace();
    assert!(project_context::read(&ws, "Acme")
        .unwrap()
        .databases
        .is_empty());
    project_context::link_database(&ws, "Acme", "specs_acme").unwrap();
    project_context::link_database(&ws, "Acme", "specs_acme_copy").unwrap();
    project_context::link_database(&ws, "Acme", "specs_acme").unwrap();
    assert_eq!(
        project_context::read(&ws, "Acme").unwrap().databases,
        ["specs_acme", "specs_acme_copy"]
    );
    project_context::unlink_database(&ws, "Acme", "specs_acme").unwrap();
    assert_eq!(
        project_context::read(&ws, "Acme").unwrap().databases,
        ["specs_acme_copy"]
    );
}

#[test]
fn a_line_of_memory_can_be_forgotten() {
    let (_d, ws) = workspace();
    project_context::set_memory(&ws, "Acme", "- One warehouse.\n- They say offer.").unwrap();
    project_context::forget_memory(&ws, "Acme", "- One warehouse.").unwrap();
    assert_eq!(
        project_context::read(&ws, "Acme").unwrap().memory,
        "- They say offer."
    );
}

#[test]
fn screenshots_use_the_projects_database_of_the_sessions_version() {
    use project_context::pick_database;
    let linked = vec![
        ("specs_acme_18".to_string(), "18.0".to_string()),
        ("specs_acme_19".to_string(), "19.0".to_string()),
    ];
    assert_eq!(
        pick_database(None, &linked, Some("19.0")).as_deref(),
        Some("specs_acme_19")
    );
    assert_eq!(
        pick_database(None, &linked, None).as_deref(),
        Some("specs_acme_18")
    );
    // An automatic database is replaced; one the person chose is kept.
    assert_eq!(
        pick_database(Some(("specs_19_0_sale_demo", true)), &linked, Some("19.0")).as_deref(),
        Some("specs_acme_19")
    );
    assert_eq!(
        pick_database(Some(("specs_db_mine", false)), &linked, Some("19.0")),
        None
    );
    assert_eq!(
        pick_database(Some(("specs_acme_18", false)), &linked, Some("19.0")),
        None
    );
    assert_eq!(
        pick_database(None, &linked, Some("17.0")),
        None,
        "no database of that version"
    );
}

fn linked_module(d: &std::path::Path, ws: &Workspace) -> std::path::PathBuf {
    let repo = d.join("repo");
    let m = repo.join("acme_partner");
    fs::create_dir_all(m.join("views")).unwrap();
    fs::write(m.join("__manifest__.py"), "{'name': 'X'}").unwrap();
    fs::write(m.join("views/a.xml"), "<odoo/>").unwrap();
    fs::write(m.join("views/b.xml"), "<odoo/>").unwrap();
    project_context::add_module_folder(ws, "Acme", &repo).unwrap();
    m
}

fn copy_of(ws: &Workspace, file: &str) -> std::path::PathBuf {
    project_context::dir(ws, "Acme")
        .unwrap()
        .join("addons/acme_partner")
        .join(file)
}

#[test]
fn a_file_deleted_from_a_linked_module_leaves_the_copy() {
    let (d, ws) = workspace();
    let m = linked_module(d.path(), &ws);
    project_context::sync_addons(&ws, "Acme").unwrap();
    assert!(copy_of(&ws, "views/a.xml").is_file());
    // Deleting an older file leaves the newest time of the module unchanged.
    fs::remove_file(m.join("views/a.xml")).unwrap();
    project_context::sync_addons(&ws, "Acme").unwrap();
    assert!(!copy_of(&ws, "views/a.xml").exists());
    assert!(copy_of(&ws, "views/b.xml").is_file());
}

#[test]
fn a_module_that_cannot_be_copied_keeps_its_last_copy_and_is_reported() {
    let (d, ws) = workspace();
    let m = linked_module(d.path(), &ws);
    project_context::sync_addons(&ws, "Acme").unwrap();
    fs::write(m.join("views/a.xml"), b"<odoo>\xff\xfe</odoo>").unwrap();
    let problems = project_context::sync_addons(&ws, "Acme").unwrap();
    let addons = project_context::addons(&ws, "Acme").unwrap();
    assert_eq!(addons.modules, ["acme_partner"], "the last copy still runs");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("acme_partner"), "{problems:?}");
    assert_eq!(
        fs::read_to_string(copy_of(&ws, "views/a.xml")).unwrap(),
        "<odoo/>"
    );
    assert!(copy_of(&ws, "views/b.xml").is_file());
}

#[test]
fn a_failed_import_keeps_the_module_and_leaves_no_unpacked_files() {
    let (d, ws) = workspace();
    let source = studio_zip(d.path());
    project_context::import_studio(&ws, "Acme", &source).unwrap();
    let xml = d
        .path()
        .join("src/studio_customization/data/ir_model_fields.xml");
    fs::write(&xml, b"<odoo>\xff</odoo>").unwrap();
    if source.is_file() {
        fs::remove_file(&source).unwrap();
        let zipped = Command::new("zip")
            .args(["-qr", source.to_str().unwrap(), "studio_customization"])
            .current_dir(d.path().join("src"))
            .status()
            .unwrap();
        assert!(zipped.success());
    }
    assert!(project_context::import_studio(&ws, "Acme", &source).is_err());
    let context = project_context::dir(&ws, "Acme").unwrap();
    let kept = context.join("modules/studio_customization/data/ir_model_fields.xml");
    assert!(fs::read_to_string(kept)
        .unwrap()
        .contains("x_studio_credit_hold"));
    let leftovers: Vec<_> = fs::read_dir(&context)
        .unwrap()
        .chain(fs::read_dir(context.join("modules")).unwrap())
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(".tmp") || n.contains("import"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn reading_a_projects_context_creates_no_folders() {
    let (d, ws) = workspace();
    project_context::read(&ws, "Acme").unwrap();
    project_context::prompt(&ws, "Acme").unwrap();
    project_context::addons(&ws, "Acme").unwrap();
    project_context::memory_file(&ws, "Acme").unwrap();
    assert!(!d.path().join("Acme/.context").exists());
}
