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
    /// What the installed Claude Code lists, for which build of it: asking takes a
    /// few seconds, and the answer only changes when the CLI is updated.
    claude_models: Mutex<Option<(ClaudeBuild, Vec<specs_core::models::Model>)>>,
    /// The last plan usage per AI service: its endpoint is rate limited.
    pub usage: specs_core::usage::UsageCache,
}

/// One build of the Claude CLI: its path and when it was last written.
pub(super) type ClaudeBuild = (std::path::PathBuf, Option<std::time::SystemTime>);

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
            claude_models: Mutex::default(),
            usage: Default::default(),
        }
    }

    pub(super) fn remember_assistants(&self, statuses: Vec<ProviderStatus>) {
        *self.assistants_seen.lock().unwrap() = Some((std::time::Instant::now(), statuses));
    }

    pub(super) fn claude_models_for(
        &self,
        build: &ClaudeBuild,
    ) -> Option<Vec<specs_core::models::Model>> {
        let seen = self.claude_models.lock().unwrap();
        seen.as_ref()
            .filter(|(b, _)| b == build)
            .map(|(_, m)| m.clone())
    }

    pub(super) fn remember_claude_models(
        &self,
        build: ClaudeBuild,
        models: Vec<specs_core::models::Model>,
    ) {
        *self.claude_models.lock().unwrap() = Some((build, models));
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
