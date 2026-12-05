import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import Modal from "./Modal";
import DrawingThumb from "./DrawingThumb";
import ProjectContextDialog, { type ProjectContextActions } from "./ProjectContextDialog";
import ProjectDatabases, { type ProjectDatabaseActions } from "./ProjectDatabases";
import type { ProjectInfo, SessionRef } from "../lib/types";
import type { ProjectOverview } from "../lib/bindings/ProjectOverview";
import type { ProjectFile } from "../lib/bindings/ProjectFile";
import type { FileContent } from "../lib/bindings/FileContent";

export interface ProjectPageActions extends ProjectContextActions, ProjectDatabaseActions {
  overview: (project: string) => Promise<ProjectOverview>;
  openFile: (project: string, sessionId: string | null, name: string) => Promise<FileContent>;
  loadScene: (ref: SessionRef) => Promise<string>;
}

export interface ProjectPageProps {
  project: ProjectInfo;
  actions: ProjectPageActions;
  onOpenSession: (ref: SessionRef) => void;
  onNewSession: (project: string) => void;
  defaultVersion?: string;
  versions?: string[];
}

type Tab = "sessions" | "drawings" | "files" | "databases";

function when(ms: number): string {
  return new Date(ms).toLocaleDateString([], { day: "numeric", month: "short", year: "numeric" });
}

/**
 * A project's own page, like a Claude Desktop project: its sessions, a gallery of
 * every drawing, every file (the project's and each session's), and on the side
 * the context every session reads.
 */
export default function ProjectPage({
  project,
  actions,
  onOpenSession,
  onNewSession,
  defaultVersion = "19.0",
  versions,
}: ProjectPageProps) {
  const name = project.name;
  const [tab, setTab] = useState<Tab>("sessions");
  const [overview, setOverview] = useState<ProjectOverview | null>(null);
  const [viewing, setViewing] = useState<{
    file: ProjectFile;
    content: FileContent | null;
    error?: string;
  } | null>(null);

  // The project's databases, and a counter that makes the side panel load again.
  const [databases, setDatabases] = useState<string[]>([]);
  const [contextAt, setContextAt] = useState(0);
  const refresh = useCallback(() => {
    actions
      .overview(name)
      .then(setOverview)
      .catch(() => setOverview({ drawings: [], files: [] }));
    actions
      .load(name)
      .then((c) => setDatabases(c.databases))
      .catch(() => setDatabases([]));
  }, [actions, name]);
  useEffect(refresh, [refresh, project.sessions.length]);

  const sessions = [...project.sessions].sort((a, b) => b.updated_at - a.updated_at);
  const drawings = overview?.drawings ?? [];
  const files = overview?.files ?? [];

  async function view(file: ProjectFile) {
    setViewing({ file, content: null });
    try {
      setViewing({ file, content: await actions.openFile(name, file.sessionId, file.name) });
    } catch (e) {
      setViewing({ file, content: null, error: String(e) });
    }
  }

  // The line under the tabs slides to the one chosen; the content slides in from its side.
  const tabList = useRef<HTMLDivElement>(null);
  const [bar, setBar] = useState<{ left: number; width: number } | null>(null);
  const [from, setFrom] = useState<"left" | "right">("right");
  useLayoutEffect(() => {
    const el = tabList.current?.querySelector<HTMLElement>('[aria-selected="true"]');
    if (el) setBar({ left: el.offsetLeft, width: el.offsetWidth });
  }, [tab, sessions.length, drawings.length, files.length]);
  const order: Tab[] = ["sessions", "drawings", "databases", "files"];
  const choose = (next: Tab) => {
    setFrom(order.indexOf(next) < order.indexOf(tab) ? "left" : "right");
    setTab(next);
  };

  const tabs: [Tab, string, number][] = [
    ["sessions", "Sessions", sessions.length],
    ["drawings", "Drawings", drawings.length],
    ["databases", "Databases", databases.length],
    ["files", "Files", files.length],
  ];

  return (
    <div className="project-page">
      <div className="project-main">
        <div className="project-head">
          <h1>{name}</h1>
          <button type="button" className="btn btn-primary" onClick={() => onNewSession(name)}>
            New session
          </button>
        </div>
        <div role="tablist" className="project-tabs" ref={tabList}>
          {tabs.map(([id, label, count]) => (
            <button
              key={id}
              role="tab"
              type="button"
              aria-selected={tab === id}
              className="project-tab"
              onClick={() => choose(id)}
            >
              {label} <span className="project-count">{count}</span>
            </button>
          ))}
          {bar && <span className="project-tab-bar" style={{ left: bar.left, width: bar.width }} />}
        </div>
        <div key={tab} className={`project-panel from-${from}`} role="tabpanel">
          {tab === "sessions" && (
            <ul className="project-list" aria-label="Sessions">
              {sessions.length === 0 && <p className="context-hint">No sessions yet.</p>}
              {sessions.map((s) => (
                <li key={s.id}>
                  <button
                    type="button"
                    className="project-row"
                    onClick={() => onOpenSession({ project: name, sessionId: s.id })}
                  >
                    <span className="context-name">{s.title}</span>
                    <span className="context-hint">{when(s.updated_at)}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}

          {tab === "drawings" && (
            <div className="drawing-grid" aria-label="Drawings">
              {overview && drawings.length === 0 && <p className="context-hint">No drawings yet.</p>}
              {drawings.map((d) => (
                <button
                  key={d.sessionId}
                  type="button"
                  className="drawing-card"
                  onClick={() => onOpenSession({ project: name, sessionId: d.sessionId })}
                >
                  <DrawingThumb
                    title={d.title}
                    load={() => actions.loadScene({ project: name, sessionId: d.sessionId })}
                  />
                  <span className="drawing-title">{d.title}</span>
                  <span className="context-hint">
                    {when(d.updatedAt)} · {d.elements} elements
                  </span>
                </button>
              ))}
            </div>
          )}

          {tab === "databases" && (
            <ProjectDatabases
              project={name}
              linked={databases}
              actions={actions}
              defaultVersion={defaultVersion}
              versions={versions}
              onChanged={() => {
                refresh();
                setContextAt((n) => n + 1);
              }}
            />
          )}

          {tab === "files" && (
            <ul className="project-list" aria-label="Files">
              {overview && files.length === 0 && <p className="context-hint">No files yet.</p>}
              {files.map((f) => (
                <li key={`${f.sessionId ?? ""}/${f.name}`}>
                  <button type="button" className="project-row" onClick={() => view(f)}>
                    <span className="context-name">{f.shown}</span>
                    <span className="context-badge">{f.sessionTitle ?? "Project"}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>

      <aside className="project-side" aria-label="Project context">
        <ProjectContextDialog
          key={contextAt}
          project={name}
          actions={actions}
          onClose={() => {}}
          embedded
          onChanged={refresh}
        />
      </aside>

      {viewing && (
        <Modal label={viewing.file.shown} onClose={() => setViewing(null)} width="860px">
          <div className="dialog file-viewer">
            <h2>{viewing.file.shown}</h2>
            {viewing.error && (
              <div role="alert" className="dialog-error">
                {viewing.error}
              </div>
            )}
            {viewing.content?.image && <img src={viewing.content.image} alt={viewing.file.shown} />}
            {viewing.content?.text !== undefined && viewing.content?.text !== null && (
              <pre className="file-text">{viewing.content.text}</pre>
            )}
            <div className="dialog-actions">
              <button type="button" className="btn" onClick={() => setViewing(null)}>
                Close
              </button>
            </div>
          </div>
        </Modal>
      )}
    </div>
  );
}
