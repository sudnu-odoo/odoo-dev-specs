use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use odoo_runtime::doctor::Probe;
use odoo_runtime::runtime::{Runtime as OdooRuntime, Tools};
use specs_core::chat::ClaudeConfig;
use specs_core::providers::ProviderStatus;
use specs_core::settings::SettingsStore;
use specs_core::workspace::Workspace;
use tokio::sync::oneshot;

/// Opens a command for the user to follow (a login), or says why it could not.
pub type Launcher = dyn Fn(&[String]) -> Result<(), String> + Send + Sync;

pub struct AppState {
    pub workspace: Arc<Workspace>,
    pub claude: Option<ClaudeConfig>,
    /// Session id -> cancel switch of its running turn. The entry stays until the
    /// turn has really ended (the switch is taken when cancelling), so a new turn
    /// cannot start while the old process is still shutting down.
    pub running: Mutex<HashMap<String, Option<oneshot::Sender<()>>>>,
    pub providers: Arc<dyn Fn() -> Vec<ProviderStatus> + Send + Sync>,
    pub launch: Arc<Launcher>,
    pub settings: Arc<SettingsStore>,
    pub probe: Arc<dyn Fn() -> Probe + Send + Sync>,
    pub odoo: Arc<OdooRuntime>,
    pub setup: Arc<crate::setup::SetupState>,
    /// The last check of the assistants and when: checking runs their CLIs (over a
    /// second with agy), too slow to repeat for every message.
    assistants_seen: Mutex<Option<(std::time::Instant, Vec<ProviderStatus>)>>,
}

const ASSISTANTS_FRESH: std::time::Duration = std::time::Duration::from_secs(60);

impl AppState {
    pub fn new(
        workspace: Workspace,
        claude: Option<ClaudeConfig>,
        settings: SettingsStore,
    ) -> Self {
        Self {
            workspace: Arc::new(workspace),
            claude,
            running: Mutex::default(),
            providers: Arc::new(crate::environment::provider_status),
            launch: Arc::new(crate::environment::open_in_terminal),
            settings: Arc::new(settings),
            probe: Arc::new(crate::environment::probe),
            odoo: Arc::new(OdooRuntime::for_app(
                OdooRuntime::default_root(),
                Tools::default(),
            )),
            setup: Arc::default(),
            assistants_seen: Mutex::default(),
        }
    }

    pub(super) fn remember_assistants(&self, statuses: Vec<ProviderStatus>) {
        *self.assistants_seen.lock().unwrap() = Some((std::time::Instant::now(), statuses));
    }

    pub(super) fn recent_assistants(&self) -> Option<Vec<ProviderStatus>> {
        self.assistants_seen
            .lock()
            .unwrap()
            .as_ref()
            .filter(|(at, _)| at.elapsed() < ASSISTANTS_FRESH)
            .map(|(_, statuses)| statuses.clone())
    }

    pub fn with_odoo(mut self, runtime: OdooRuntime) -> Self {
        self.odoo = Arc::new(runtime);
        self
    }

    pub fn with_setup(mut self, hooks: crate::setup::SetupHooks) -> Self {
        self.setup = Arc::new(crate::setup::SetupState::new(hooks));
        self
    }

    pub fn with_providers(
        mut self,
        status: impl Fn() -> Vec<ProviderStatus> + Send + Sync + 'static,
    ) -> Self {
        self.providers = Arc::new(status);
        self
    }

    pub fn with_launcher(
        mut self,
        launch: impl Fn(&[String]) -> Result<(), String> + Send + Sync + 'static,
    ) -> Self {
        self.launch = Arc::new(launch);
        self
    }

    pub fn with_probe(mut self, probe: impl Fn() -> Probe + Send + Sync + 'static) -> Self {
        self.probe = Arc::new(probe);
        self
    }
}
