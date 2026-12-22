import { useCallback, useEffect, useState } from "react";
import Modal, { SHEET_WIDTH } from "./Modal";
import RowMenu from "./RowMenu";
import { Icon, type IconName } from "./Icon";
import ArtifactsDialog from "./ArtifactsDialog";
import EditProjectDialog from "./EditProjectDialog";
import ProjectContextDialog, { type ProjectContextActions } from "./ProjectContextDialog";
import ProjectDatabases, { type ProjectDatabaseActions } from "./ProjectDatabases";
import type { ProjectInfo, SessionRef } from "../lib/types";
import type { Drawing } from "../lib/bindings/Drawing";
import type { ProjectContext } from "../lib/bindings/ProjectContext";
import type { ProjectOverview } from "../lib/bindings/ProjectOverview";

export interface ProjectPageActions extends ProjectContextActions, ProjectDatabaseActions {
  overview: (project: string) => Promise<ProjectOverview>;
  loadScene: (ref: SessionRef) => Promise<string>;
  renameProject: (project: string, name: string) => Promise<void>;
  setDescription: (project: string, text: string) => Promise<void>;
  /** Open a session's drawing in its own window. */
  openDrawing: (ref: SessionRef, title: string) => Promise<void>;
}

export interface ProjectPageProps {
  project: ProjectInfo;
  actions: ProjectPageActions;
  onOpenSession: (ref: SessionRef) => void;
  /** Start a session in the project with its first message. */
  onStartSession: (project: string, text: string) => void;
  onDeleteProject: (project: string) => void;
  /** After a rename, so the app follows the project to its new name. */
  onRenamed: (name: string) => void;
  defaultVersion?: string;
  versions?: string[];
}

type Popup = "rename" | "details" | "artifacts" | "databases" | null;

/** "Today", "Yesterday", "3 days ago", then the date. */
export function dayText(ms: number, now = Date.now()): string {
  const days = Math.floor(
    (new Date(now).setHours(0, 0, 0, 0) - new Date(ms).setHours(0, 0, 0, 0)) / 86_400_000,
  );
  if (days <= 0) return "Today";
  if (days === 1) return "Yesterday";
  if (days < 7) return `${days} days ago`;
  return new Date(ms).toLocaleDateString([], { day: "numeric", month: "short", year: "numeric" });
}

export default function ProjectPage(props: ProjectPageProps) {
  return <ProjectContents key={props.project.name} {...props} />;
}

/** A project, like a Claude Desktop project: start a session, find past ones, and its shared context. */
function ProjectContents({
  project,
  actions,
  onOpenSession,
  onStartSession,
  onDeleteProject,
  onRenamed,
  defaultVersion = "19.0",
  versions,
}: ProjectPageProps) {
  const name = project.name;
  const [overview, setOverview] = useState<ProjectOverview | null>(null);
  const [context, setContext] = useState<ProjectContext | null>(null);
  const [revision, setRevision] = useState(0);
  const [contextKey, setContextKey] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [popup, setPopup] = useState<Popup>(null);
  const refresh = useCallback(() => setRevision((n) => n + 1), []);

  useEffect(() => {
    let current = true;
    setError(null);
    Promise.all([actions.overview(name), actions.load(name)])
      .then(([nextOverview, nextContext]) => {
        if (!current) return;
        setOverview(nextOverview);
        setContext(nextContext);
      })
      .catch((e) => current && setError(String(e)));
    return () => {
      current = false;
    };
  }, [actions, name, revision, project.sessions.length]);

  const sessions = [...project.sessions].sort((a, b) => b.updated_at - a.updated_at);
  const drawings = overview?.drawings ?? [];
  const databases = context?.databases ?? [];
  const clientModules =
    (context?.moduleFolders.reduce((n, f) => n + f.modules.length, 0) ?? 0) +
    (context?.modules.filter((m) => m.source === "module").length ?? 0);
  const hasStudio = context?.modules.some((m) => m.source === "studio") ?? false;
  const description = context?.description ?? "";

  async function saveDetails(nextName: string, nextDescription: string) {
    if (nextDescription !== description) await actions.setDescription(name, nextDescription);
    if (nextName !== name) {
      await actions.renameProject(name, nextName);
      onRenamed(nextName);
    } else refresh();
  }

  const customizations = (
    <ProjectContextDialog
      key={contextKey}
      project={name}
      actions={actions}
      onClose={() => {}}
      embedded
      rows={["modules", "studio"]}
      onChanged={refresh}
    />
  );

  return (
    <div className="project-page">
      <nav className="project-crumbs" aria-label="Breadcrumb">
        <span className="project-crumb-root">Projects</span>
        <span aria-hidden="true">/</span>
        <span className="project-crumb-current">{name}</span>
        <RowMenu
          label={name}
          className="project-crumb-menu"
          items={[
            { text: "Rename", icon: "pencil", run: () => setPopup("rename") },
            { text: "Edit details", icon: "note", run: () => setPopup("details") },
            { text: "Delete", icon: "trash", danger: true, run: () => onDeleteProject(name) },
          ]}
        />
      </nav>

      <div className="project-body">
        <main className="project-main">
          <h1>{name}</h1>
          {description && <p className="project-description">{description}</p>}
          <SessionComposer project={name} onStart={(text) => onStartSession(name, text)} />
          {error && (
            <div role="alert" className="project-error">
              Could not load the project: {error}
              <button className="btn btn-small" onClick={refresh}>
                Try again
              </button>
            </div>
          )}
          <h2 className="project-section-title">Sessions</h2>
          <ul className="project-list" aria-label="Sessions">
            {sessions.length === 0 && (
              <li className="project-empty">No sessions yet. Ask something above.</li>
            )}
            {sessions.map((s) => (
              <li key={s.id}>
                <button
                  type="button"
                  className="project-row"
                  onClick={() => onOpenSession({ project: name, sessionId: s.id })}
                >
                  <span className="context-name">{s.title}</span>
                  <span className="context-hint">{dayText(s.updated_at)}</span>
                </button>
              </li>
            ))}
          </ul>
        </main>

        <aside className="project-side" aria-label="Project context">
          <ProjectContextDialog
            key={contextKey}
            project={name}
            actions={actions}
            onClose={() => {}}
            embedded
            rows={["instructions", "memory", "files"]}
            onChanged={refresh}
          />
          <ul className="context-rows" aria-label="Project results">
            <SideRow
              icon="shapes"
              label="Artifacts"
              meta={drawings.length ? String(drawings.length) : null}
              onClick={() => setPopup("artifacts")}
            />
            <SideRow
              icon="database"
              label="Databases"
              meta={databases.length ? String(databases.length) : null}
              onClick={() => setPopup("databases")}
            />
          </ul>
        </aside>
      </div>

      {(popup === "rename" || popup === "details") && (
        <EditProjectDialog
          name={name}
          description={description}
          nameOnly={popup === "rename"}
          onSave={saveDetails}
          onClose={() => setPopup(null)}
        />
      )}
      {popup === "artifacts" && (
        <ArtifactsDialog
          drawings={drawings}
          loadScene={(sessionId) => actions.loadScene({ project: name, sessionId })}
          onOpen={(d: Drawing) =>
            void actions
              .openDrawing({ project: name, sessionId: d.sessionId }, d.title)
              .catch((e) => setError(String(e)))
          }
          onClose={() => setPopup(null)}
        />
      )}
      {popup === "databases" && (
        <Modal label="Databases" onClose={() => setPopup(null)} width={SHEET_WIDTH}>
          <div className="dialog sheet databases-sheet">
            <div className="sheet-head">
              <h2>Databases</h2>
              <div className="sheet-tools">
                <button
                  type="button"
                  className="icon-btn sheet-close"
                  aria-label="Close"
                  title="Close"
                  onClick={() => setPopup(null)}
                >
                  <Icon name="close" size={18} />
                </button>
              </div>
            </div>
            <div className="sheet-body">
              <ProjectDatabases
                project={name}
                actions={actions}
                clientModules={clientModules}
                hasStudio={hasStudio}
                defaultVersion={defaultVersion}
                versions={versions}
                customizations={customizations}
                onChanged={() => {
                  refresh();
                  setContextKey((n) => n + 1);
                }}
              />
            </div>
          </div>
        </Modal>
      )}
    </div>
  );
}

function SideRow({
  icon,
  label,
  meta,
  onClick,
}: {
  icon: IconName;
  label: string;
  meta: string | null;
  onClick: () => void;
}) {
  return (
    <li className="context-row">
      <button
        type="button"
        className="context-row-main"
        aria-label={`View ${label.toLowerCase()}`}
        onClick={onClick}
      >
        <Icon name={icon} size={18} />
        <span className="context-row-label">{label}</span>
        {meta && <span className="context-row-meta">{meta}</span>}
        <span className="context-row-chevron" aria-hidden="true">
          <Icon name="chevron" size={16} />
        </span>
      </button>
    </li>
  );
}

/** Ask the first question of a new session; Enter sends, Shift+Enter adds a line. */
function SessionComposer({ project, onStart }: { project: string; onStart: (text: string) => void }) {
  const [text, setText] = useState("");
  const send = () => {
    if (!text.trim()) return;
    onStart(text.trim());
    setText("");
  };
  return (
    <form
      className="composer project-composer"
      onSubmit={(e) => {
        e.preventDefault();
        send();
      }}
    >
      <textarea
        aria-label="New session"
        placeholder={`New session in ${project}`}
        rows={2}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            send();
          }
        }}
      />
      <div className="composer-bar">
        <span className="composer-spacer" />
        <button
          type="submit"
          className="send-btn"
          aria-label="Start session"
          title="Start session"
          disabled={!text.trim()}
        >
          <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">
            <path
              d="M8 13V3M3.5 7.5 8 3l4.5 4.5"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.6"
              strokeLinecap="round"
            />
          </svg>
        </button>
      </div>
    </form>
  );
}
