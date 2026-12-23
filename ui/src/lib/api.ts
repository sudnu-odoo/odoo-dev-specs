// Typed IPC boundary; command handlers live in src-tauri/src/commands/.
// Components never call `invoke` directly.
import type { Access } from "./bindings/Access";
import type { Attachment } from "./bindings/Attachment";
import type { ContextFile } from "./bindings/ContextFile";
import type { ContextModule } from "./bindings/ContextModule";
import type { ProjectContext } from "./bindings/ProjectContext";
import type { ModuleFolder } from "./bindings/ModuleFolder";
import type { ProjectOverview } from "./bindings/ProjectOverview";
import type { FileContent } from "./bindings/FileContent";
import type { GithubStatus } from "./bindings/GithubStatus";
import type { SearchHit } from "./bindings/SearchHit";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  ChatEventPayload,
  AppRelease,
  DatabaseForm,
  Edition,
  SetupStatus,
  SetupTask,
  DatabaseInfo,
  Hosting,
  OdooVersions,
  PublishedVersions,
  NewDatabase,
  EnvReport,
  Model,
  ProviderStatus,
  Settings,
  DiagramTarget,
  ProjectInfo,
  SessionData,
  SessionMeta,
  SessionRef,
} from "./types";
import type { Customization } from "./bindings/Customization";
import type { NewProjectDatabase } from "./bindings/NewProjectDatabase";
import type { ProjectDatabase } from "./bindings/ProjectDatabase";
import type { VersionGuess } from "./bindings/VersionGuess";
import type { ProviderUsage } from "./bindings/ProviderUsage";
import type { Skill } from "./bindings/Skill";
import type { SkillDraft } from "./bindings/SkillDraft";
import type { SkillInfo } from "./bindings/SkillInfo";

export const api = {
  listProjects: () => invoke<ProjectInfo[]>("list_projects"),
  createProject: (name: string) => invoke<void>("create_project", { name }),
  createSession: (project: string, title: string) =>
    invoke<SessionMeta>("create_session", { project, title }),
  renameSession: (ref: SessionRef, title: string) =>
    invoke<SessionMeta>("rename_session", { sessionId: ref.sessionId, title }),
  deleteSession: (ref: SessionRef) => invoke<void>("delete_session", { sessionId: ref.sessionId }),
  deleteProject: (project: string) => invoke<void>("delete_project", { project }),
  /** Put a session in a project ("" = none). */
  moveSession: (sessionId: string, project: string) => invoke<void>("move_session", { sessionId, project }),
  pinSession: (sessionId: string, pinned: boolean) => invoke<void>("pin_session", { sessionId, pinned }),
  pinProject: (project: string, pinned: boolean) => invoke<void>("pin_project", { project, pinned }),
  /** What every session of a project reads: instructions, files, the client's modules. */
  projectContext: (project: string) => invoke<ProjectContext>("project_context", { project }),
  setProjectInstructions: (project: string, text: string) =>
    invoke<void>("set_project_instructions", { project, text }),
  addProjectFile: (project: string, path: string) =>
    invoke<ContextFile>("add_project_file", { project, path }),
  removeProjectFile: (project: string, name: string) =>
    invoke<void>("remove_project_file", { project, name }),
  aiUsage: (force: boolean) => invoke<ProviderUsage[]>("ai_usage", { force }),
  listSkills: () => invoke<SkillInfo[]>("list_skills"),
  readSkill: (id: string) => invoke<Skill>("read_skill", { id }),
  /** A new skill when `id` is null, else that one of the person's own. */
  saveSkill: (id: string | null, draft: SkillDraft) => invoke<SkillInfo>("save_skill", { id, draft }),
  deleteSkill: (id: string) => invoke<void>("delete_skill", { id }),
  duplicateSkill: (id: string) => invoke<SkillInfo>("duplicate_skill", { id }),
  /** A `.md` file, or a folder holding `SKILL.md`. */
  exportSkill: (id: string, dest: string) => invoke<void>("export_skill", { id, dest }),
  /** Claude Code drafts a skill from a description; nothing is saved. */
  writeSkillWithAi: (request: string) => invoke<SkillDraft>("write_skill_with_ai", { request }),
  /** Open a project file in the computer's default app. */
  launchProjectFile: (project: string, name: string, sessionId: string | null = null, output = false) =>
    invoke<void>("launch_project_file", { project, sessionId, output, name }),
  /** A thumbnail data URL for a picture or PDF; null for other kinds. */
  projectFilePreview: (project: string, name: string) =>
    invoke<string | null>("project_file_preview", { project, name }),
  /** The client's Studio export (.zip); replaces the previous one. Customer records are left out. */
  importProjectStudio: (project: string, path: string) =>
    invoke<ContextModule[]>("import_project_studio", { project, path }),
  /** Modules in a zip (Odoo Online), copied without customer records. */
  importProjectModules: (project: string, path: string) =>
    invoke<ContextModule[]>("import_project_modules", { project, path }),
  /** A project's page: every session's drawing and every file. */
  projectOverview: (project: string) => invoke<ProjectOverview>("project_overview", { project }),
  openProjectFile: (project: string, sessionId: string | null, name: string, output = false) =>
    invoke<FileContent>("open_project_file", { project, sessionId, output, name }),
  removeProjectModule: (project: string, name: string) =>
    invoke<void>("remove_project_module", { project, name }),
  forgetProjectMemory: (project: string, line: string) =>
    invoke<void>("forget_project_memory", { project, line }),
  /** A project's databases with where each client module stands on them. */
  projectDatabases: (project: string) => invoke<ProjectDatabase[]>("project_databases", { project }),
  /** Make a database in the project (can take minutes). */
  /** Drop one of the project's databases. */
  deleteProjectDatabase: (project: string, database: string) =>
    invoke<void>("delete_project_database", { project, database }),
  createProjectDatabase: (project: string, database: NewProjectDatabase) =>
    invoke<string>("create_project_database", { project, database }),
  setDefaultProjectDatabase: (project: string, database: string) =>
    invoke<void>("set_default_project_database", { project, database }),
  /** Install client modules or Studio customizations on some databases (can take minutes). */
  installProjectCustomization: (project: string, databases: string[], customization: Customization) =>
    invoke<void>("install_project_customization", { project, databases, customization }),
  clientModulesVersion: (project: string) => invoke<VersionGuess>("client_modules_version", { project }),
  /** Database name → the project it belongs to. */
  /** The owner name under which a database outside projects keeps its client modules and Studio export. */
  ownDatabaseCustomizations: (database: string) =>
    invoke<string>("own_database_customizations", { database }),
  renameProject: (project: string, name: string) => invoke<void>("rename_project", { project, name }),
  setProjectDescription: (project: string, text: string) =>
    invoke<void>("set_project_description", { project, text }),
  databaseProjects: () => invoke<Record<string, string>>("database_projects"),
  /** Link a folder of the client's modules (an Odoo.sh repository). */
  addProjectModuleFolder: (project: string, path: string) =>
    invoke<ModuleFolder>("add_project_module_folder", { project, path }),
  removeProjectModuleFolder: (project: string, path: string) =>
    invoke<void>("remove_project_module_folder", { project, path }),
  leaveOutProjectModule: (project: string, path: string, module: string) =>
    invoke<void>("leave_out_project_module", { project, path, module }),
  /** Install the project's modules into each of its databases (can take minutes). */
  installProjectModules: (project: string) => invoke<void>("install_project_modules", { project }),
  loadSession: (ref: SessionRef) => invoke<SessionData>("load_session", { sessionId: ref.sessionId }),
  loadScene: (ref: SessionRef) => invoke<string>("load_scene", { sessionId: ref.sessionId }),
  saveScene: (ref: SessionRef, scene: string) =>
    invoke<void>("save_scene", { sessionId: ref.sessionId, scene }),
  sendMessage: (
    ref: SessionRef,
    text: string,
    model: string | null,
    effort: string | null,
    attachments?: Attachment[],
  ) =>
    invoke<void>("send_message", {
      sessionId: ref.sessionId,
      text,
      model,
      effort,
      attachments: attachments ?? null,
    }),
  /** Sessions matching a search, by title and by what was said in them (Ctrl+K). */
  searchSessions: (query: string) => invoke<SearchHit[]>("search_sessions", { query }),
  /** Prepare a PDF for the AI: its text (personal data removed) and a layout picture. */
  attachFile: (ref: SessionRef, path: string) =>
    invoke<Attachment>("attach_file", { sessionId: ref.sessionId, path }),
  cancelTurn: (sessionId: string) => invoke<void>("cancel_turn", { sessionId }),
  /** Ids of the sessions whose assistant is answering right now. */
  runningSessions: () => invoke<string[]>("running_sessions"),
  onChatEvent: (handler: (payload: ChatEventPayload) => void): Promise<UnlistenFn> =>
    listen<ChatEventPayload>("chat-event", (e) => handler(e.payload)),
  /** Show the diagram in its own window (or point that window at another session). */
  openDiagramWindow: (ref: SessionRef, title: string) =>
    invoke<void>("open_diagram_window", { ...ref, title }),
  /** Close the diagram window; the main window shows the diagram again. */
  dockDiagramWindow: () => invoke<void>("dock_diagram_window"),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  checkEnvironment: () => invoke<EnvReport>("check_environment"),
  listModels: () => invoke<Model[]>("list_models"),
  providerStatus: () => invoke<ProviderStatus[]>("provider_status"),
  /** Open the provider's login in a terminal window. */
  loginProvider: (provider: string) => invoke<void>("login_provider", { provider }),
  listDatabases: () => invoke<DatabaseInfo[]>("list_databases"),
  /** The suggested name and available editions for a new database of this version. */
  databaseForm: (version: string) => invoke<DatabaseForm>("database_form", { version }),
  createDatabase: (database: NewDatabase) => invoke<DatabaseInfo>("create_database", { database }),
  renameDatabase: (name: string, label: string) => invoke<void>("rename_database", { name, label }),
  duplicateDatabase: (name: string, label: string) =>
    invoke<DatabaseInfo>("duplicate_database", { name, label }),
  resetDatabase: (name: string) => invoke<void>("reset_database", { name }),
  deleteDatabase: (name: string) => invoke<void>("delete_database", { name }),
  /** Start the database's Odoo if needed; returns its login page address. */
  startDatabase: (name: string) => invoke<string>("start_database", { name }),
  stopDatabase: (name: string) => invoke<void>("stop_database", { name }),
  /** The database a session's screenshots use; null = Auto. */
  setSessionDatabase: (ref: SessionRef, database: string | null) =>
    invoke<void>("set_session_database", { sessionId: ref.sessionId, database }),
  /** What the chat's Odoo action waits for ("Creating database…"), or null. */
  odooProgress: (sessionId: string) => invoke<string | null>("odoo_progress", { sessionId }),
  /** What the AI may do on the session's database. */
  setSessionAccess: (sessionId: string, access: Access) =>
    invoke<void>("set_session_access", { sessionId, access }),
  /** The version the AI asked for when it needed Odoo and the session had no database. */
  sessionWaitsForDatabase: (sessionId: string) =>
    invoke<string | null>("session_waits_for_database", { sessionId }),
  /** Make the session's database in the picked version; returns its name. */
  createSessionDatabase: (sessionId: string, version: string) =>
    invoke<string>("create_session_database", { sessionId, version }),
  /** A newer version on GitHub, or null (always null in development builds). */
  checkUpdate: () => invoke<AppRelease | null>("check_update"),
  /** Install it with the password window; the app restarts when done. */
  installUpdate: (version: string) => invoke<void>("install_update", { version }),
  setupStatus: () => invoke<SetupStatus>("setup_status"),
  /** Use the Odoo source found on the computer where it is; returns the versions. */
  useFoundSources: () => invoke<string[]>("use_found_sources"),
  /** Use a folder the person picked; returns the Odoo version found in it. */
  useSourceFolder: (path: string) => invoke<string>("use_source_folder", { path }),
  /** Whether the app can read Odoo's repositories (needed only to download versions). */
  githubStatus: () => invoke<GithubStatus>("github_status_cmd"),
  /** Reinstall PostgreSQL's programs (its databases are kept); progress as the "tools" task. */
  repairPostgres: () => invoke<void>("repair_postgres"),
  /** Stop using a version's folder (e.g. one that was moved); its files stay. */
  forgetSource: (version: string, edition: Edition) => invoke<void>("forget_source", { version, edition }),
  /** Install a version's Python packages in the background (task "python:<version>"). */
  prepareOdoo: (version: string) => invoke<void>("prepare_odoo", { version }),
  /** Every check as plain text for support, without personal paths. */
  setupReport: () => invoke<string>("setup_report"),
  /** Install and start what the computer is missing (one password prompt). */
  installTools: () => invoke<void>("install_tools"),
  /** Start a background download; progress arrives through onSetupProgress. */
  downloadOdoo: (version: string, edition: Edition) => invoke<void>("download_odoo", { version, edition }),
  /** Make the app's SSH key and add it to GitHub with one sign-in (a terminal window). */
  githubConnect: () => invoke<void>("github_connect"),
  odooVersions: () => invoke<OdooVersions>("odoo_versions"),
  odooPublishedVersions: () => invoke<PublishedVersions>("odoo_published_versions"),
  removeOdooVersion: (version: string) => invoke<void>("remove_odoo_version", { version }),
  updateOdooVersion: (version: string) => invoke<void>("update_odoo_version", { version }),
  setSessionVersion: (ref: SessionRef, version: string | null) =>
    invoke<void>("set_session_version", { sessionId: ref.sessionId, version }),
  useOdooFolder: (version: string, edition: Edition, path: string) =>
    invoke<void>("use_odoo_folder", { version, edition, path }),
  onSetupProgress: (handler: (update: { key: string; task: SetupTask }) => void): Promise<UnlistenFn> =>
    listen<{ key: string; task: SetupTask }>("setup-progress", (e) => handler(e.payload)),
  setSessionHosting: (ref: SessionRef, hosting: Hosting | null) =>
    invoke<void>("set_session_hosting", { sessionId: ref.sessionId, hosting }),
  /** In the diagram window: the main window selected another session. */
  onDiagramSession: (handler: (target: DiagramTarget) => void): Promise<UnlistenFn> =>
    listen<DiagramTarget>("diagram-session", (e) => handler(e.payload)),
  /** In the main window: the diagram window was closed. */
  onDiagramDocked: (handler: () => void): Promise<UnlistenFn> => listen("diagram-docked", () => handler()),
};
