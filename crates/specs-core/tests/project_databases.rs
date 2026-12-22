//! A chat in a project runs on one of the project's databases, with the
//! project's client modules installed on it. Odoo is faked by
//! `odoo_runtime::testing`.

use std::fs;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use odoo_runtime::runtime::{NewDatabase, Runtime};
use odoo_runtime::testing::{calls, fake_tools};
use specs_core::project_context;
use specs_core::project_databases::{self, DatabaseDefaults};
use specs_core::providers::Provider;
use specs_core::workspace::Workspace;

/// The fake programs are rewritten per test; one at a time avoids "Text file busy".
fn serial() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|p| p.into_inner())
}

struct Env {
    dir: tempfile::TempDir,
    ws: Workspace,
    runtime: Runtime,
    _serial: MutexGuard<'static, ()>,
}

impl Env {
    fn new() -> Env {
        let serial = serial();
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let ws = Workspace::new(d.join("specs"));
        ws.create_project("Acme").unwrap();
        let runtime = Runtime::new(d.join("runtime"), fake_tools(d, &[], false))
            .with_odoo_git_url("https://example.invalid/odoo.git")
            .with_downloads_dir(d.join("odoo-versions"))
            .with_network_timeout(Duration::from_secs(2));
        Env {
            dir,
            ws,
            runtime,
            _serial: serial,
        }
    }

    fn client_module(&self, name: &str) {
        let repo = self.dir.path().join("client-repo");
        let m = repo.join(name);
        fs::create_dir_all(&m).unwrap();
        fs::write(m.join("__manifest__.py"), "{'name': 'Client module'}").unwrap();
        project_context::add_module_folder(&self.ws, "Acme", &repo).unwrap();
    }

    fn chat(&self) -> String {
        self.ws
            .create_session("Acme", "Discount approval", Provider::Claude)
            .unwrap()
            .id
    }

    fn prepare(&self, chat: &str) -> String {
        project_databases::prepare_chat_database(&self.ws, chat, &self.runtime, &defaults())
            .unwrap()
            .database
    }

    /// The last odoo-bin call that installed modules on `db`.
    fn last_install_on(&self, db: &str) -> String {
        calls(self.dir.path())
            .into_iter()
            .rfind(|c| {
                c.starts_with("odoo ") && c.contains(&format!("-d {db} ")) && c.contains(" -i ")
            })
            .unwrap_or_else(|| panic!("nothing installed on {db}: {:?}", calls(self.dir.path())))
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = self.runtime.stop_all();
    }
}

fn defaults() -> DatabaseDefaults {
    DatabaseDefaults {
        version: "19.0".into(),
        demo_data: false,
    }
}

fn copies_dir(ws: &Workspace) -> std::path::PathBuf {
    project_context::dir(ws, "Acme").unwrap().join("addons")
}

fn installs(call: &str, module: &str, addons: &Path) -> bool {
    call.contains(&format!(" -i {module}"))
        && call.contains(&format!("--addons-path {},", addons.display()))
}

#[test]
fn a_chat_in_a_project_without_a_database_gets_one_with_the_client_modules() {
    let env = Env::new();
    env.client_module("acme_sale");
    let chat = env.chat();

    let db = env.prepare(&chat);

    assert_eq!(
        project_context::read(&env.ws, "Acme").unwrap().databases,
        std::slice::from_ref(&db)
    );
    assert_eq!(
        env.ws.session(&chat).unwrap().database.as_deref(),
        Some(db.as_str())
    );
    let install = env.last_install_on(&db);
    assert!(
        installs(&install, "acme_sale", &copies_dir(&env.ws)),
        "{install}"
    );
}

#[test]
fn a_chat_on_a_database_outside_the_project_moves_to_the_projects_database() {
    let env = Env::new();
    env.client_module("acme_sale");
    let project_db = env.prepare(&env.chat());
    let outside = env
        .runtime
        .create_database(&NewDatabase {
            label: "Somewhere else".into(),
            version: "19.0".into(),
            modules: vec![],
            demo_data: false,
            enterprise: false,
        })
        .unwrap()
        .name;
    let chat = env.chat();
    env.ws.set_database(&chat, Some(&outside)).unwrap();

    assert_eq!(env.prepare(&chat), project_db);
    assert_eq!(
        env.ws.session(&chat).unwrap().database.as_deref(),
        Some(project_db.as_str())
    );
}

#[test]
fn client_modules_added_after_the_database_are_installed_before_the_next_turn() {
    let env = Env::new();
    let chat = env.chat();
    let db = env.prepare(&chat);

    env.client_module("acme_stock");
    env.prepare(&chat);

    let install = env.last_install_on(&db);
    assert!(
        installs(&install, "acme_stock", &copies_dir(&env.ws)),
        "{install}"
    );
}
