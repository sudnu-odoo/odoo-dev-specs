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
use specs_core::project_databases::{
    self, CantInstallReason, Customization, ModuleState, NewProjectDatabase, VersionGuess,
};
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

    /// What the AI's Odoo action does first: get the chat's database ready. When
    /// the project has none yet, the person picks 19.0 and the app makes it.
    fn prepare(&self, chat: &str) -> String {
        self.prepare_with_progress(chat).0
    }

    fn prepare_with_progress(&self, chat: &str) -> (String, Vec<String>) {
        let mut lines = Vec::new();
        let mut progress = |p: project_databases::Preparing| lines.push(p.to_string());
        let found =
            project_databases::database_for_odoo(&self.ws, chat, &self.runtime, &mut progress);
        let db = match found {
            Err(e) if e.is::<project_databases::NoDatabaseYet>() => {
                project_databases::create_session_database(
                    &self.ws,
                    chat,
                    &self.runtime,
                    "19.0",
                    false,
                    &mut progress,
                )
                .unwrap()
            }
            found => found
                .unwrap()
                .expect("a project chat gets a project database"),
        };
        (db, lines)
    }

    fn updates(&self) -> Vec<String> {
        calls(self.dir.path())
            .into_iter()
            .filter(|c| c.starts_with("odoo ") && c.contains(" -u "))
            .collect()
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

/// Where the test's client modules are linked from: Odoo runs them from there.
fn client_repo(env: &Env) -> std::path::PathBuf {
    env.dir.path().join("client-repo").canonicalize().unwrap()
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
        installs(&install, "acme_sale", &client_repo(&env)),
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
fn client_modules_added_after_the_database_are_installed_when_added() {
    let env = Env::new();
    let chat = env.chat();
    let db = env.prepare(&chat);

    env.client_module("acme_stock");
    project_databases::install_on_all(&env.ws, "Acme", &env.runtime).unwrap();

    let install = env.last_install_on(&db);
    assert!(
        installs(&install, "acme_stock", &client_repo(&env)),
        "{install}"
    );
}

fn new_project_database(label: &str, client_modules: bool, studio: bool) -> NewProjectDatabase {
    NewProjectDatabase {
        label: label.into(),
        version: "19.0".into(),
        enterprise: false,
        demo_data: false,
        apps: vec![],
        client_modules,
        studio,
    }
}

impl Env {
    fn create(&self, new: &NewProjectDatabase) -> String {
        project_databases::create(&self.ws, "Acme", new, &self.runtime).unwrap()
    }

    fn installed_on(&self, db: &str, module: &str) -> bool {
        calls(self.dir.path()).iter().any(|c| {
            c.starts_with("odoo ")
                && c.contains(&format!("-d {db} "))
                && c.contains(&format!(" -i {module}"))
        })
    }
}

#[test]
fn new_chats_use_the_default_database() {
    let env = Env::new();
    let first = env.create(&new_project_database("Acme client setup", true, true));
    let second = env.create(&new_project_database("Acme test", true, true));
    project_databases::set_default(&env.ws, "Acme", &second).unwrap();

    assert_eq!(env.prepare(&env.chat()), second);
    let listed = project_databases::list(&env.ws, "Acme", &env.runtime).unwrap();
    let default: Vec<_> = listed
        .iter()
        .filter(|d| d.is_default)
        .map(|d| &d.name)
        .collect();
    assert_eq!(default, [&second]);
    assert!(listed.iter().any(|d| d.name == first && !d.is_default));
}

#[test]
fn a_standard_database_never_gets_the_client_modules() {
    let env = Env::new();
    env.client_module("acme_sale");
    let standard = env.create(&new_project_database("Acme standard", false, false));
    let chat = env.chat();
    env.ws.set_database(&chat, Some(&standard)).unwrap();

    assert_eq!(env.prepare(&chat), standard);
    assert!(
        !env.installed_on(&standard, "acme_sale"),
        "{:?}",
        calls(env.dir.path())
    );
    let listed = project_databases::list(&env.ws, "Acme", &env.runtime).unwrap();
    assert!(!listed[0].client_modules && !listed[0].studio);
}

#[test]
fn client_modules_can_be_installed_on_a_standard_database_later() {
    let env = Env::new();
    env.client_module("acme_sale");
    let standard = env.create(&new_project_database("Acme standard", false, false));

    project_databases::install_on(
        &env.ws,
        "Acme",
        std::slice::from_ref(&standard),
        Customization::ClientModules,
        &env.runtime,
    )
    .unwrap();

    let install = env.last_install_on(&standard);
    assert!(
        installs(&install, "acme_sale", &client_repo(&env)),
        "{install}"
    );
    assert!(project_databases::list(&env.ws, "Acme", &env.runtime).unwrap()[0].client_modules);
}

#[test]
fn a_database_belongs_to_one_project_only() {
    let env = Env::new();
    let db = env.create(&new_project_database("Acme client setup", true, true));
    env.ws.create_project("Telbix").unwrap();

    let err = project_context::link_database(&env.ws, "Telbix", &db).unwrap_err();

    assert!(format!("{err:#}").contains("Acme"), "{err:#}");
    let owners = project_databases::owners(&env.ws).unwrap();
    assert_eq!(owners.get(&db).map(String::as_str), Some("Acme"));
}

#[test]
fn a_database_shared_by_several_projects_stays_with_the_first_one() {
    let env = Env::new();
    env.ws.create_project("Telbix").unwrap();
    // As older versions allowed: the same database linked to two projects.
    for project in ["Acme", "Telbix"] {
        let dir = project_context::create_dir(&env.ws, project).unwrap();
        fs::write(
            dir.join("project.json"),
            r#"{"databases":["specs_db_shared"]}"#,
        )
        .unwrap();
    }

    let moved = project_databases::give_shared_databases_one_project(&env.ws).unwrap();

    let owners: Vec<_> = ["Acme", "Telbix"]
        .into_iter()
        .filter(|p| project_context::read(&env.ws, p).unwrap().databases == ["specs_db_shared"])
        .collect();
    assert_eq!(owners.len(), 1, "{owners:?}");
    assert_eq!(
        moved.len(),
        1,
        "one note for the project that lost it: {moved:?}"
    );
}

#[test]
fn the_version_of_a_new_database_comes_from_the_client_modules() {
    let env = Env::new();
    let repo = env.dir.path().join("client-repo");
    for name in ["acme_sale", "acme_stock"] {
        fs::create_dir_all(repo.join(name)).unwrap();
        fs::write(
            repo.join(name).join("__manifest__.py"),
            "{'name': 'X', 'version': '17.0.1.2.0', 'depends': ['sale']}",
        )
        .unwrap();
    }
    project_context::add_module_folder(&env.ws, "Acme", &repo).unwrap();

    assert_eq!(
        project_databases::client_modules_version(&env.ws, "Acme").unwrap(),
        VersionGuess::One("17.0".into())
    );

    fs::write(
        repo.join("acme_stock/__manifest__.py"),
        "{'name': 'X', 'version': '16.0.1.0.0'}",
    )
    .unwrap();
    assert_eq!(
        project_databases::client_modules_version(&env.ws, "Acme").unwrap(),
        VersionGuess::Mixed(vec!["16.0".into(), "17.0".into()])
    );
}

#[test]
fn deleting_a_project_deletes_its_databases() {
    let env = Env::new();
    let db = env.create(&new_project_database("Acme client setup", true, true));

    project_databases::delete_project(&env.ws, "Acme", &env.runtime).unwrap();

    assert!(!env.runtime.databases().unwrap().contains(&db));
    assert!(env.ws.list().unwrap().iter().all(|p| p.name != "Acme"));
}

#[test]
fn deleting_a_project_database_drops_it_and_the_project_forgets_it() {
    let env = Env::new();
    let first = env.create(&new_project_database("Acme one", false, false));
    let second = env.create(&new_project_database("Acme two", false, false));
    project_databases::set_default(&env.ws, "Acme", &second).unwrap();

    project_databases::delete(&env.ws, "Acme", &second, &env.runtime).unwrap();

    assert!(!env.runtime.databases().unwrap().contains(&second));
    let linked = project_context::linked_databases(&env.ws, "Acme").unwrap();
    assert_eq!(linked.len(), 1);
    assert_eq!(linked[0].name, first);
    assert!(
        linked[0].is_default,
        "the remaining database becomes the default"
    );
    assert!(
        project_databases::delete(&env.ws, "Acme", "someone_elses_db", &env.runtime).is_err(),
        "only the project's own databases can be deleted from it"
    );
}

impl Env {
    fn client_module_with(&self, name: &str, manifest: &str) {
        let repo = self.dir.path().join("client-repo");
        let m = repo.join(name);
        fs::create_dir_all(&m).unwrap();
        fs::write(m.join("__manifest__.py"), manifest).unwrap();
        project_context::add_module_folder(&self.ws, "Acme", &repo).unwrap();
    }

    fn states(&self, db: &str) -> Vec<(String, ModuleState)> {
        project_databases::details(&self.ws, "Acme", db, &self.runtime)
            .unwrap()
            .module_states
            .into_iter()
            .map(|m| (m.name, m.state))
            .collect()
    }

    fn state_of(&self, db: &str, module: &str) -> ModuleState {
        self.states(db)
            .into_iter()
            .find(|(name, _)| name == module)
            .unwrap_or_else(|| panic!("{module} not listed: {:?}", self.states(db)))
            .1
    }
}

#[test]
fn installed_client_modules_are_up_to_date_until_their_files_change() {
    let env = Env::new();
    env.client_module("acme_sale");
    env.client_module("acme_stock");
    let chat = env.chat();
    let db = env.prepare(&chat);
    assert_eq!(env.state_of(&db, "acme_sale"), ModuleState::UpToDate);

    let file = env.dir.path().join("client-repo/acme_stock/models.py");
    fs::write(file, "# changed by the consultant").unwrap();

    assert_eq!(env.state_of(&db, "acme_stock"), ModuleState::UpdateReady);
    assert_eq!(env.state_of(&db, "acme_sale"), ModuleState::UpToDate);
}

#[test]
fn changed_client_modules_wait_for_update_now() {
    let env = Env::new();
    env.client_module("acme_stock");
    let db = env.prepare(&env.chat());
    let file = env.dir.path().join("client-repo/acme_stock/models.py");
    fs::write(file, "# changed by the consultant").unwrap();

    env.client_module("acme_report");
    project_databases::install_on_all(&env.ws, "Acme", &env.runtime).unwrap();
    env.prepare(&env.chat());
    assert!(env.updates().is_empty(), "{:?}", env.updates());
    assert_eq!(env.state_of(&db, "acme_stock"), ModuleState::UpdateReady);

    project_databases::install_on(
        &env.ws,
        "Acme",
        std::slice::from_ref(&db),
        Customization::ClientModules,
        &env.runtime,
    )
    .unwrap();
    assert!(env.updates().iter().any(|c| c.contains(" -u acme_stock ")));
    assert_eq!(env.state_of(&db, "acme_stock"), ModuleState::UpToDate);
}

#[test]
fn adding_client_modules_to_a_project_without_a_database_makes_none() {
    let env = Env::new();
    env.client_module("acme_sale");

    project_databases::install_on_all(&env.ws, "Acme", &env.runtime).unwrap();

    assert!(env.runtime.databases().unwrap().is_empty());
}

#[test]
fn a_loose_chat_without_customizations_gets_no_database_from_here() {
    let env = Env::new();
    let chat = env
        .ws
        .create_session("", "Loose chat", Provider::Claude)
        .unwrap()
        .id;

    let db =
        project_databases::database_for_odoo(&env.ws, &chat, &env.runtime, &mut |_| {}).unwrap();

    assert_eq!(db, None);
}

#[test]
fn the_ai_makes_no_database_and_waits_for_the_person_to_pick_a_version() {
    let env = Env::new();
    env.client_module("acme_sale");
    let chat = env.chat();

    let found = project_databases::database_for_odoo(&env.ws, &chat, &env.runtime, &mut |_| {});

    assert!(found.unwrap_err().is::<project_databases::NoDatabaseYet>());
    assert!(env.runtime.databases().unwrap().is_empty());

    let db = project_databases::create_session_database(
        &env.ws,
        &chat,
        &env.runtime,
        "18.0",
        false,
        &mut |_| {},
    )
    .unwrap();
    let meta = env.ws.session(&chat).unwrap();
    assert_eq!(meta.database.as_deref(), Some(db.as_str()));
    assert_eq!(
        meta.version.as_deref(),
        Some("18.0"),
        "the session takes the database's version"
    );
    assert!(env.last_install_on(&db).contains("acme_sale"));
}

#[test]
fn the_chat_shows_what_odoo_waits_for() {
    let env = Env::new();
    env.client_module("acme_sale");
    env.client_module("acme_stock");

    let (_, lines) = env.prepare_with_progress(&env.chat());

    assert_eq!(
        lines,
        [
            "Creating database 19.0 named Acme client setup…",
            "Installing client modules… 1 of 2",
            "Installing client modules… 2 of 2",
        ]
    );
}

#[test]
fn a_client_module_added_later_shows_not_installed() {
    let env = Env::new();
    let chat = env.chat();
    let db = env.prepare(&chat);

    env.client_module("acme_report");

    assert_eq!(env.state_of(&db, "acme_report"), ModuleState::NotInstalled);
}

#[test]
fn a_module_with_a_missing_dependency_is_not_installed_and_the_others_are() {
    let env = Env::new();
    env.client_module_with(
        "acme_invoice",
        "{'name': 'X', 'depends': ['base', 'partner_firstname']}",
    );
    env.client_module("acme_sale");
    let db = env.prepare(&env.chat());

    assert_eq!(
        env.state_of(&db, "acme_invoice"),
        ModuleState::CantInstall {
            reason: CantInstallReason::MissingDependency {
                module: "partner_firstname".into()
            }
        }
    );
    assert_eq!(env.state_of(&db, "acme_sale"), ModuleState::UpToDate);
    assert!(!env.installed_on(&db, "acme_invoice"));
}

#[test]
fn a_module_for_another_odoo_version_is_not_installed() {
    let env = Env::new();
    env.client_module_with("acme_old", "{'name': 'X', 'version': '16.0.1.0.0'}");
    let db = env.prepare(&env.chat());

    assert_eq!(
        env.state_of(&db, "acme_old"),
        ModuleState::CantInstall {
            reason: CantInstallReason::OtherVersion {
                version: "16.0".into()
            }
        }
    );
}

#[test]
fn a_module_gone_from_the_folder_but_still_installed_is_shown_as_removed() {
    let env = Env::new();
    env.client_module("acme_legacy");
    env.client_module("acme_sale");
    let db = env.prepare(&env.chat());

    fs::remove_dir_all(env.dir.path().join("client-repo/acme_legacy")).unwrap();

    assert_eq!(
        env.state_of(&db, "acme_legacy"),
        ModuleState::RemovedFromFolder
    );
}

#[test]
fn a_database_outside_projects_gets_client_modules_too() {
    let env = Env::new();
    let db = env
        .runtime
        .create_database(&NewDatabase {
            label: "Sales demo".into(),
            version: "19.0".into(),
            modules: vec![],
            demo_data: false,
            enterprise: false,
        })
        .unwrap()
        .name;
    let owner = project_databases::own_customizations(&env.ws, &db).unwrap();
    let repo = env.dir.path().join("loose-repo");
    fs::create_dir_all(repo.join("acme_sale")).unwrap();
    fs::write(repo.join("acme_sale/__manifest__.py"), "{'name': 'X'}").unwrap();
    project_context::add_module_folder(&env.ws, &owner, &repo).unwrap();

    project_databases::install_on_all(&env.ws, &owner, &env.runtime).unwrap();

    assert!(env.installed_on(&db, "acme_sale"));
    let details = project_databases::details(&env.ws, &owner, &db, &env.runtime).unwrap();
    assert_eq!(details.module_states[0].state, ModuleState::UpToDate);
    assert!(project_databases::owners(&env.ws).unwrap().is_empty());
    let projects: Vec<String> = env.ws.list().unwrap().into_iter().map(|p| p.name).collect();
    assert_eq!(projects, ["Acme"]);
}

#[test]
fn a_loose_chat_installs_its_databases_new_client_modules_before_odoo() {
    let env = Env::new();
    let db = env
        .runtime
        .create_database(&NewDatabase {
            label: "Sales demo".into(),
            version: "19.0".into(),
            modules: vec![],
            demo_data: false,
            enterprise: false,
        })
        .unwrap()
        .name;
    let owner = project_databases::own_customizations(&env.ws, &db).unwrap();
    let repo = env.dir.path().join("loose-repo");
    fs::create_dir_all(repo.join("acme_sale")).unwrap();
    fs::write(repo.join("acme_sale/__manifest__.py"), "{'name': 'X'}").unwrap();
    project_context::add_module_folder(&env.ws, &owner, &repo).unwrap();
    let chat = env
        .ws
        .create_session("", "Loose chat", Provider::Claude)
        .unwrap()
        .id;
    env.ws.set_database(&chat, Some(&db)).unwrap();

    let mut lines = Vec::new();
    let used = project_databases::database_for_odoo(&env.ws, &chat, &env.runtime, &mut |p| {
        lines.push(p.to_string())
    })
    .unwrap();

    assert_eq!(used, Some(db.clone()));
    assert!(env.installed_on(&db, "acme_sale"));
    assert_eq!(lines, ["Installing client modules… 1 of 1"]);
}

#[test]
fn chats_outside_projects_do_not_break_finding_database_owners() {
    let env = Env::new();
    env.ws
        .create_session("", "Loose chat", Provider::Claude)
        .unwrap();
    let db = env.prepare(&env.chat());

    let owners = project_databases::owners(&env.ws).unwrap();

    assert_eq!(owners.get(&db).map(String::as_str), Some("Acme"));
    assert_eq!(
        project_context::owner_of(&env.ws, &db).unwrap().as_deref(),
        Some("Acme")
    );
}

#[test]
fn the_details_show_the_size_and_the_lines_of_custom_code() {
    let env = Env::new();
    env.client_module_with("acme_sale", "{'name': 'X',\n\n 'depends': ['base']}");
    let m = env.dir.path().join("client-repo/acme_sale");
    fs::create_dir_all(m.join("views")).unwrap();
    fs::write(
        m.join("models.py"),
        "from odoo import models\n\n\nclass A:\n    pass\n",
    )
    .unwrap();
    fs::write(m.join("views/a.xml"), "<odoo>\n</odoo>\n").unwrap();
    fs::write(m.join("static.png"), "not code\nnot code\n").unwrap();
    let db = env.prepare(&env.chat());

    let details = project_databases::details(&env.ws, "Acme", &db, &env.runtime).unwrap();

    // Manifest 2 + models.py 3 + a.xml 2; blank lines and pictures do not count.
    assert_eq!(details.custom_lines, 7);
}
