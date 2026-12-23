import { useEffect, useMemo, useRef, useState } from "react";
import ConfirmDialog from "./components/ConfirmDialog";
import type { Attachment } from "./lib/bindings/Attachment";
import { useAppTheme } from "./lib/canvasTheme";
import { Panel, PanelGroup, PanelResizeHandle } from "react-resizable-panels";
import { useDatabases } from "./app/useDatabases";
import { useOdooProgress } from "./app/useOdooProgress";
import { useDatabaseQuestion } from "./app/useDatabaseQuestion";
import VersionQuestion from "./components/VersionQuestion";
import type { DatabaseInfo } from "./lib/types";
import { useOdooVersions } from "./app/useOdooVersions";
import { useSetup } from "./app/useSetup";
import { newestFirst, preferredVersion } from "./lib/versions";
import { useSpecsApp } from "./app/useSpecsApp";
import NewDatabaseDialog from "./components/NewDatabaseDialog";
import SetupScreen from "./components/SetupScreen";
import UpdateBanner from "./components/UpdateBanner";
import type { SessionRef } from "./lib/types";
import type { SkillInfo } from "./lib/bindings/SkillInfo";
import { Icon } from "./components/Icon";

const sameSession = (a: SessionRef | null, b: SessionRef | null) =>
  !!a && !!b && a.project === b.project && a.sessionId === b.sessionId;
import DatabaseMenu from "./components/DatabaseMenu";
import DatabasesPage from "./components/DatabasesPage";
import ChatPanel from "./components/ChatPanel";
import SessionDiagram from "./components/SessionDiagram";
import SettingsPanel from "./components/SettingsPanel";
import Sidebar from "./components/Sidebar";
import { useAssistants } from "./app/useAssistants";
import { useSpecPanel } from "./app/useSpecPanel";
import SessionHeader from "./components/SessionHeader";
import SkillsPage, { type SkillActions } from "./components/SkillsPage";
import { pickSavePath } from "./lib/pickSavePath";
import { ArtifactFile, ArtifactList, type ArtifactSource } from "./components/SessionArtifacts";
import NewProjectDialog from "./components/NewProjectDialog";
import ProjectContextDialog from "./components/ProjectContextDialog";
import ProjectPage, { type ProjectPageActions } from "./components/ProjectPage";
import { api } from "./lib/api";
import { pickFile } from "./lib/pickFile";
import { pickFolder } from "./lib/pickFolder";
import { openExternal } from "./lib/openExternal";

const contextActions: ProjectPageActions & DatabaseCustomizationsActions = {
  overview: api.projectOverview,
  renameProject: api.renameProject,
  setDescription: api.setProjectDescription,
  openDrawing: api.openDiagramWindow,
  loadScene: api.loadScene,
  load: api.projectContext,
  saveInstructions: api.setProjectInstructions,
  addFile: api.addProjectFile,
  removeFile: api.removeProjectFile,
  launchFile: api.launchProjectFile,
  filePreview: api.projectFilePreview,
  forgetMemory: api.forgetProjectMemory,
  importStudio: api.importProjectStudio,
  importModules: api.importProjectModules,
  removeModule: api.removeProjectModule,
  addModuleFolder: api.addProjectModuleFolder,
  removeModuleFolder: api.removeProjectModuleFolder,
  leaveOutModule: api.leaveOutProjectModule,
  installModules: api.installProjectModules,
  projectDatabases: api.projectDatabases,
  databaseForm: api.databaseForm,
  createProjectDatabase: api.createProjectDatabase,
  setDefaultDatabase: api.setDefaultProjectDatabase,
  installCustomization: api.installProjectCustomization,
  clientModulesVersion: api.clientModulesVersion,
  openDatabase: async (name) => openExternal(await api.startDatabase(name)),
  ownCustomizations: api.ownDatabaseCustomizations,
  startDatabase: async (name) => void (await api.startDatabase(name)),
  stopDatabase: api.stopDatabase,
  deleteDatabase: api.deleteProjectDatabase,
  pickFile,
  pickFolder,
};
import SearchPalette from "./components/SearchPalette";
import DatabaseCustomizations, {
  type DatabaseCustomizationsActions,
} from "./components/DatabaseCustomizations";
import { useShortcut } from "./app/useShortcut";
import { getTextSize, setTextSize, stepTextSize, useAppTextSize } from "./lib/textSize";

/**
 * The databases a chat may pick: its project's own (a database belongs to one
 * project), or, outside projects, those of no project in the chat's version
 * (only they can serve its screenshots).
 */
function chatDatabases(
  all: DatabaseInfo[],
  owners: Record<string, string>,
  project: string,
  version: string | null,
): DatabaseInfo[] {
  if (project) return all.filter((d) => owners[d.name] === project);
  return all.filter((d) => !owners[d.name] && (!version || d.version === version));
}

const SKILLS: SkillActions = {
  list: api.listSkills,
  read: api.readSkill,
  save: api.saveSkill,
  remove: api.deleteSkill,
  duplicate: api.duplicateSkill,
  importFrom: api.importSkill,
  exportTo: api.exportSkill,
  writeWithAi: api.writeSkillWithAi,
  pickFile: () => pickFile("Import a skill", [{ name: "Skill", extensions: ["md"] }]),
  pickFolder: () => pickFolder("Import a skill folder (holding SKILL.md)"),
  pickSavePath: (name) => pickSavePath("Export the skill", name, { name: "Skill", extensions: ["md"] }),
};

const ARTIFACTS: ArtifactSource = {
  overview: api.projectOverview,
  openFile: api.openProjectFile,
  launchFile: api.launchProjectFile,
};

export default function App() {
  useAppTheme();
  useAppTextSize();
  useShortcut("=", () => setTextSize(stepTextSize(getTextSize(), 1)));
  useShortcut("+", () => setTextSize(stepTextSize(getTextSize(), 1)));
  useShortcut("-", () => setTextSize(stepTextSize(getTextSize(), -1)));
  useShortcut("0", () => setTextSize(1));
  const app = useSpecsApp();
  const spec = useSpecPanel();
  const shownSession = app.selected?.sessionId;
  const backToList = spec.back;
  useEffect(() => backToList(), [shownSession, backToList]);
  const [dialog, setDialog] = useState<"search" | "project" | null>(null);
  const [contextProject, setContextProject] = useState<string | null>(null);
  useShortcut("k", () => setDialog("search"));
  useShortcut("n", () => {
    setView("session");
    app.newSession();
  });
  const dbs = useDatabases();
  const versions = useOdooVersions();
  // Only versions on this computer are offered, the newest stable one first.
  const localVersions = newestFirst(versions.downloaded.map((v) => v.version));
  const startVersion = preferredVersion(localVersions) ?? "19.0";
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [deletingSessionDb, setDeletingSessionDb] = useState<DatabaseInfo | null>(null);
  const [view, setView] = useState<"session" | "databases" | "skills" | "project">("session");
  // Skills for the chat's "/" menu; read again after the Skills page is left.
  const [chatSkills, setChatSkills] = useState<SkillInfo[]>([]);
  useEffect(() => {
    if (view !== "skills") api.listSkills().then(setChatSkills, () => {});
  }, [view]);
  const [pageProject, setPageProject] = useState<string | null>(null);
  const main = useRef<HTMLDivElement>(null);
  const focusCreatedProject = useRef(false);
  useEffect(() => {
    if (view !== "project" || !focusCreatedProject.current) return;
    const composer = main.current?.querySelector<HTMLElement>(".project-composer textarea");
    if (composer) {
      composer.focus({ preventScroll: true });
      focusCreatedProject.current = false;
    }
  }, [view, pageProject]);
  // A project to show in the sidebar, chosen in the search (`at` makes each pick new).
  const [reveal, setReveal] = useState<{ project: string; at: number } | null>(null);
  // "New database…" from a session's chip: the form, then the session it is for.
  const [newDatabaseFor, setNewDatabaseFor] = useState<SessionRef | null>(null);
  const [creatingFor, setCreatingFor] = useState<SessionRef | null>(null);
  // A database being made for a session: a message sent there waits for it, so the
  // assistant does not pick or make another one meanwhile.
  const creations = useRef(new Map<string, Promise<void>>());
  const [waitingFor, setWaitingFor] = useState<string | null>(null);
  const send = async (text: string, attachments?: Attachment[]) => {
    const id = app.selected?.sessionId;
    const pending = id ? creations.current.get(id) : undefined;
    if (pending) {
      setWaitingFor(id!);
      await pending.catch(() => {});
      setWaitingFor(null);
    }
    await app.send(text, attachments);
  };

  // Which database each session uses, from the session list (refreshed after each
  // answer, when the assistant may have picked one).
  const sessions = useMemo(
    () => app.projects.flatMap((p) => p.sessions.map((s) => ({ project: p.name, ...s }))),
    [app.projects],
  );
  const usage = useMemo(() => {
    const count: Record<string, number> = {};
    for (const s of sessions) if (s.database) count[s.database] = (count[s.database] ?? 0) + 1;
    return count;
  }, [sessions]);
  const openSession = sessions.find(
    (s) => s.project === app.selected?.project && s.id === app.selected?.sessionId,
  );
  const sessionVersion = openSession?.version ?? null;
  const projectActions = useMemo(
    () => ({ ...contextActions, renameProject: app.renameProject }),
    [app.renameProject],
  );
  const [customizing, setCustomizing] = useState<string | null>(null);
  const odooProgress = useOdooProgress(app.selected?.sessionId ?? null, app.chat.running);
  const databaseQuestion = useDatabaseQuestion(app.selected?.sessionId ?? null, app.chat.running);
  const refreshApp = app.refresh;
  const pickVersion = async (version: string) => {
    if (await databaseQuestion.create(version)) {
      await refreshApp();
      reloadDatabases();
      await send(`The Odoo ${version} database is ready. Continue.`);
    }
  };
  const chatProject = app.selected?.project ?? "";
  const pickable = useMemo(
    () => chatDatabases(dbs.databases, dbs.owners, chatProject, sessionVersion),
    [dbs.databases, dbs.owners, chatProject, sessionVersion],
  );
  const sessionDatabase = openSession?.database ?? null;
  const reloadDatabases = dbs.reload;
  useEffect(() => {
    reloadDatabases();
  }, [app.projects, reloadDatabases]);
  // First run: the setup shows by itself until the computer is ready.
  const setup = useSetup(versions.reload);
  // Shown by itself while the computer is not ready, until the person opens or closes it.
  const [setupChoice, setSetupOpen] = useState<boolean | null>(null);
  const setupOpen = setupChoice ?? (setup.status ? !setup.complete : null);
  useEffect(() => {
    if (setupChoice === null && setup.status) setSetupOpen(!setup.complete);
  }, [setupChoice, setup.status, setup.complete]);
  const providers = useAssistants(!!setupOpen).assistants ?? [];
  const download = setup.downloading
    ? {
        label: "Downloading Odoo",
        percent: setup.downloading.progress,
      }
    : null;

  const chat = (
    <ChatPanel
      items={app.chat.items}
      running={app.chat.running}
      hasSession={!!app.session}
      onSend={send}
      notice={
        waitingFor && waitingFor === app.selected?.sessionId
          ? "Your message will be sent as soon as the new database is ready."
          : (odooProgress ?? undefined)
      }
      onAttach={app.attach}
      onOpenSpec={() =>
        app.diagramDetached
          ? app.dockDiagram()
          : app.selected &&
            spec.show({
              kind: "drawing",
              sessionId: app.selected.sessionId,
              title: app.session?.meta.title ?? "",
            })
      }
      onStop={app.stop}
      models={app.models}
      selectedModel={app.selectedModel}
      onModelChange={app.setSelectedModel}
      effort={app.effort}
      onEffortChange={app.setEffort}
      onLogin={app.login}
      usage={app.chat.usage}
      plan={app.chat.plan}
      // Claude's limits mean nothing for Antigravity, which publishes no usage.
      showUsage={
        (app.sessionProvider ?? app.models.find((m) => m.id === app.selectedModel)?.provider) !==
        "Antigravity"
      }
      access={openSession?.access ?? "auto"}
      onAccessChange={(access) => void app.setSessionAccess(access)}
      onCompact={() => void send("/compact")}
      versions={localVersions}
      skills={chatSkills}
      question={
        databaseQuestion.waiting !== null ? (
          <VersionQuestion
            versions={localVersions}
            suggested={databaseQuestion.waiting}
            progress={databaseQuestion.progress}
            error={databaseQuestion.error}
            onPick={(v) => void pickVersion(v)}
          />
        ) : undefined
      }
      composerExtras={
        <>
          <DatabaseMenu
            databases={pickable}
            selected={sessionDatabase}
            disabled={app.chat.running}
            onChange={(name) => app.setSessionDatabase(name)}
            onCustomize={!chatProject && sessionDatabase ? () => setCustomizing(sessionDatabase) : undefined}
            onCreate={() => setNewDatabaseFor(app.selected)}
            creating={!!creatingFor && sameSession(creatingFor, app.selected)}
            onOpen={() => {
              const db = dbs.databases.find((d) => d.name === sessionDatabase);
              if (db) dbs.open(db);
            }}
            opening={!!sessionDatabase && dbs.busy[sessionDatabase] === "starting"}
            onStop={() => {
              const db = dbs.databases.find((d) => d.name === sessionDatabase);
              if (db) void dbs.stop(db);
            }}
            onDelete={() => {
              const db = dbs.databases.find((d) => d.name === sessionDatabase);
              if (db) setDeletingSessionDb(db);
            }}
            usedElsewhere={sessionDatabase ? Math.max(0, (usage[sessionDatabase] ?? 0) - 1) : 0}
          />
        </>
      }
    />
  );

  // The side panel: the session's artifacts, or one of them.
  const artifactPane = (ref: SessionRef, title: string) => {
    const item = spec.item;
    const backButton = (
      <button type="button" className="btn artifact-back" onClick={spec.back}>
        <Icon name="chevron" size={14} /> Artifacts
      </button>
    );
    if (item.kind === "drawing") {
      const own = item.sessionId === ref.sessionId;
      return (
        <SessionDiagram
          key={item.sessionId}
          sessionRef={{ project: ref.project, sessionId: item.sessionId }}
          title={own ? title : item.title}
          actions={
            <>
              {backButton}
              {own && (
                <button
                  className="btn"
                  title="Edit the diagram in a separate window"
                  onClick={app.detachDiagram}
                >
                  Open in new window
                </button>
              )}
            </>
          }
        />
      );
    }
    return (
      <div className="artifact-pane">
        <div className="artifact-pane-bar">
          {item.kind === "file" ? (
            <>
              {backButton}
              <span className="artifact-pane-title" title={item.shown}>
                {item.shown}
              </span>
              <button
                type="button"
                className="btn"
                onClick={() => void ARTIFACTS.launchFile(ref.project, item.name, item.sessionId, item.output)}
              >
                <Icon name="external" size={14} /> Open in its app
              </button>
            </>
          ) : (
            <span className="artifact-pane-title">Artifacts</span>
          )}
        </div>
        {item.kind === "file" ? (
          <ArtifactFile project={ref.project} item={item} source={ARTIFACTS} />
        ) : (
          <ArtifactList
            project={ref.project}
            sessionId={ref.sessionId}
            title={title}
            refreshKey={app.chat.running}
            source={ARTIFACTS}
            onShow={spec.show}
          />
        )}
      </div>
    );
  };

  return (
    <div className="app">
      <Sidebar
        projects={app.projects}
        sessionPosition={app.sessionPosition}
        onReorderProject={app.reorderProject}
        onReorderSession={app.reorderSession}
        reveal={reveal}
        selected={app.selected}
        onSelect={(ref) => {
          setView("session");
          app.open(ref);
        }}
        databasesOpen={view === "databases"}
        skillsOpen={view === "skills"}
        onOpenSkills={() => setView("skills")}
        running={app.runningSessions}
        download={download}
        onOpenSetup={() => setSetupOpen(true)}
        onOpenDatabases={() => setView("databases")}
        onNewSession={() => {
          setView("session");
          app.newSession();
        }}
        onNewProject={() => setDialog("project")}
        onMoveSession={app.moveSession}
        onPinSession={app.pinSession}
        onPinProject={app.pinProject}
        onSearch={() => setDialog("search")}
        onCreateSession={(project) => {
          setView("session");
          app.createSession(project);
        }}
        onDeleteSession={app.deleteSession}
        onDeleteProject={app.deleteProject}
        onOpenProjectContext={setContextProject}
        projectOpen={view === "project" ? pageProject : null}
        onOpenProject={(name) => {
          setPageProject(name);
          setView("project");
        }}
        onRenameSession={app.renameSession}
        onOpenSettings={() => setSettingsOpen(true)}
      />
      <div className="main" ref={main}>
        <UpdateBanner />
        {app.error && (
          <div role="alert" className="banner-error">
            {app.error}
            <button className="icon-btn" aria-label="Dismiss" onClick={app.dismissError}>
              ×
            </button>
          </div>
        )}
        {setupOpen === false && setup.status && !setup.complete && !setup.downloading && (
          <div role="alert" className="banner-warning">
            The setup is not finished, so some things will not work.
            <button className="btn btn-small" onClick={() => setSetupOpen(true)}>
              Open setup
            </button>
          </div>
        )}
        {view === "skills" ? (
          <SkillsPage actions={SKILLS} />
        ) : view === "databases" ? (
          <DatabasesPage
            dbs={dbs}
            usage={usage}
            defaultVersion={startVersion}
            versions={localVersions}
            onCustomize={setCustomizing}
            onAddCustomization={async (names, kind) => {
              const path =
                kind === "clientModules"
                  ? await pickFolder("Folder of the client's modules")
                  : await pickFile("Studio export", [{ name: "Zip", extensions: ["zip"] }]);
              if (path) await dbs.addCustomization(names, kind, path);
            }}
          />
        ) : view === "project" && pageProject && app.projects.some((p) => p.name === pageProject) ? (
          <ProjectPage
            project={app.projects.find((p) => p.name === pageProject)!}
            defaultVersion={startVersion}
            versions={localVersions}
            onOpenSession={(ref) => {
              setView("session");
              app.open(ref);
            }}
            actions={projectActions}
            onStartSession={(project, text) => {
              setView("session");
              void app.startSession(project, text);
            }}
            onDeleteProject={(project) => void app.deleteProject(project)}
            onRenamed={setPageProject}
          />
        ) : (
          <div className="session-view">
            {app.selected && app.session && (
              <SessionHeader
                project={app.selected.project}
                title={app.session.meta.title}
                specOpen={spec.open && !app.diagramDetached}
                onToggleSpec={() => (app.diagramDetached ? app.dockDiagram() : spec.toggle())}
                onOpenProject={() => {
                  setPageProject(app.selected!.project);
                  setView("project");
                }}
                onRename={(title) => void app.renameSession(app.selected!, title)}
              />
            )}
            {app.diagramDetached ? (
              <div className="main-panels detached">
                <div className="detached-bar">
                  The diagram is open in its own window.
                  <button className="btn btn-small" onClick={app.dockDiagram}>
                    Bring diagram back
                  </button>
                </div>
                {chat}
              </div>
            ) : spec.open && app.selected && app.session ? (
              // autoSaveId keeps the chat/spec split the user dragged to.
              <PanelGroup direction="horizontal" autoSaveId="main-split" className="main-panels">
                <Panel defaultSize={42} minSize={25}>
                  {chat}
                </Panel>
                <PanelResizeHandle className="resize-handle" />
                <Panel defaultSize={58} minSize={30}>
                  {artifactPane(app.selected, app.session.meta.title)}
                </Panel>
              </PanelGroup>
            ) : (
              <div className="main-panels chat-only">{chat}</div>
            )}
          </div>
        )}
      </div>
      {dialog === "search" && (
        <SearchPalette
          projects={app.projects}
          onClose={() => setDialog(null)}
          onOpenProject={(name) => {
            setDialog(null);
            setReveal({ project: name, at: Date.now() });
            const latest = app.projects.find((p) => p.name === name)?.sessions[0];
            if (latest) {
              setView("session");
              app.open({ project: name, sessionId: latest.id });
            }
          }}
          onOpen={(ref) => {
            setDialog(null);
            setView("session");
            app.open(ref);
          }}
        />
      )}
      {contextProject && (
        <ProjectContextDialog
          project={contextProject}
          actions={contextActions}
          onClose={() => setContextProject(null)}
        />
      )}
      {dialog === "project" && (
        <NewProjectDialog
          existing={app.projects.map((p) => p.name)}
          onCancel={() => setDialog(null)}
          onCreate={async (name) => {
            await app.createProject(name);
            focusCreatedProject.current = true;
            app.close();
            setPageProject(name);
            setView("project");
            setReveal({ project: name, at: Date.now() });
            setDialog(null);
          }}
        />
      )}
      {deletingSessionDb && (
        <ConfirmDialog
          title="Delete database?"
          message={`${deletingSessionDb.label} and all its data will be deleted. This cannot be undone.`}
          action="Delete"
          danger
          onCancel={() => setDeletingSessionDb(null)}
          onConfirm={() => {
            const db = deletingSessionDb;
            setDeletingSessionDb(null);
            void dbs.remove(db).then(() => app.setSessionDatabase(null));
          }}
        />
      )}
      {customizing && (
        <DatabaseCustomizations
          database={customizing}
          actions={contextActions}
          onClose={() => {
            setCustomizing(null);
            void dbs.reload();
          }}
        />
      )}
      {newDatabaseFor && (
        <NewDatabaseDialog
          defaultVersion={startVersion}
          versions={localVersions}
          formFor={dbs.formFor}
          onCancel={() => setNewDatabaseFor(null)}
          onCreate={async (db) => {
            const session = newDatabaseFor;
            setNewDatabaseFor(null);
            if (!session) return;
            const making = (async () => {
              setCreatingFor(session);
              try {
                const made = await dbs.create(db);
                // Made for this session, even if another one is open by now.
                if (made) await app.setSessionDatabase(made.name, session);
              } finally {
                setCreatingFor(null);
                creations.current.delete(session.sessionId);
              }
            })();
            creations.current.set(session.sessionId, making);
            await making;
          }}
        />
      )}
      {setupOpen && (
        <SetupScreen
          setup={setup}
          versions={versions}
          providers={providers}
          onLogin={app.login}
          onDone={() => {
            setSetupOpen(false);
            versions.reload();
            app.reloadModels();
          }}
        />
      )}
      {settingsOpen && (
        <SettingsPanel
          sourceDownloads={setup.sourceDownloads}
          onClose={() => {
            setSettingsOpen(false);
            // A provider may have been logged in: refresh the model picker.
            app.reloadModels();
            setup.refresh();
          }}
          onOpenSetup={() => {
            setSettingsOpen(false);
            setSetupOpen(true);
          }}
        />
      )}
    </div>
  );
}
