use std::sync::{Arc, Mutex};

use odoo_runtime::runtime::{Runtime as OdooRuntime, Tools};
use specs_core::assistant::AssistantConfig;
use specs_core::providers::ProviderStatus;
use specs_core::settings::SettingsStore;
use specs_core::workspace::Workspace;

pub struct AppState {
    pub workspace: Arc<Workspace>,
    pub assistant: AssistantConfig,
    pub running: super::running::RunningSessions,
    pub settings: Arc<SettingsStore>,
    pub odoo: Arc<OdooRuntime>,
    pub machine: Arc<crate::setup::MachineHooks>,
    pub setup: Arc<crate::setup::SetupState>,
    /// The last check of the assistants and when: checking runs their CLIs (over a
    /// second with agy), too slow to repeat for every message.
    assistants_seen: Mutex<Option<(std::time::Instant, Vec<ProviderStatus>)>>,
}

const ASSISTANTS_FRESH: std::time::Duration = std::time::Duration::from_secs(60);

impl AppState {
    pub fn new(workspace: Workspace, assistant: AssistantConfig, settings: SettingsStore) -> Self {
        Self {
            workspace: Arc::new(workspace),
            assistant,
            running: Default::default(),
            settings: Arc::new(settings),
            odoo: Arc::new(OdooRuntime::for_app(
                OdooRuntime::default_root(),
                Tools::default(),
            )),
            machine: Arc::default(),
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

    pub fn with_machine(mut self, hooks: crate::setup::MachineHooks) -> Self {
        self.machine = Arc::new(hooks);
        self
    }
}
