import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import Modal from "./Modal";
import DrawingThumb from "./DrawingThumb";
import ProjectContextDialog, { type ProjectContextActions } from "./ProjectContextDialog";
import ProjectDatabases, { type ProjectDatabaseActions } from "./ProjectDatabases";
import type { ProjectInfo, SessionRef } from "../lib/types";
import type { ProjectContext } from "../lib/bindings/ProjectContext";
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

export default function ProjectPage(props: ProjectPageProps) {
  return <ProjectContents key={props.project.name} {...props} />;
}

function ProjectContents({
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

  const [context, setContext] = useState<ProjectContext | null>(null);
  const [contextAt, setContextAt] = useState(0);
  const [revision, setRevision] = useState(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const refresh = useCallback(() => setRevision((n) => n + 1), []);
  useEffect(() => {
    let current = true;
    setLoading(true);
    setError(null);
    Promise.all([actions.overview(name), actions.load(name)])
      .then(([nextOverview, context]) => {
        if (!current) return;
        setOverview(nextOverview);
        setContext(context);
      })
      .catch((e) => {
        if (current) setError(String(e));
      })
      .finally(() => {
        if (current) setLoading(false);
      });
    return () => {
      current = false;
    };
  }, [actions, name, revision, project.sessions.length]);

  const sessions = [...project.sessions].sort((a, b) => b.updated_at - a.updated_at);
  const databases = context?.databases ?? [];
  const clientModules =
    (context?.moduleFolders.reduce((n, f) => n + f.modules.length, 0) ?? 0) +
    (context?.modules.filter((m) => m.source === "module").length ?? 0);
  const hasStudio = context?.modules.some((m) => m.source === "studio") ?? false;
  const drawings = overview?.drawings ?? [];
  const files = overview?.files ?? [];

  const fileRequest = useRef(0);
  function closeFile() {
    fileRequest.current += 1;
    setViewing(null);
  }
  async function view(file: ProjectFile) {
    const request = ++fileRequest.current;
    setViewing({ file, content: null });
    try {
      const content = await actions.openFile(name, file.sessionId, file.name);
      if (fileRequest.current === request) setViewing({ file, content });
    } catch (e) {
      if (fileRequest.current === request) setViewing({ file, content: null, error: String(e) });
    }
  }

  const [from, setFrom] = useState<"left" | "right">("right");
  function choose(next: Tab) {
    const order: Tab[] = ["sessions", "drawings", "databases", "files"];
    setFrom(order.indexOf(next) < order.indexOf(tab) ? "left" : "right");
    setTab(next);
  }
  const tabId = useId();
  const tabs: [Tab, string, number][] = [
    ["sessions", "Chats", sessions.length],
    ["drawings", "Drawings", drawings.length],
    ["databases", "Databases", databases.length],
    ["files", "Files", files.length],
  ];
  const tabList = useRef<HTMLDivElement>(null);
  const [bar, setBar] = useState({ left: 0, width: 0 });
  useLayoutEffect(() => {
    const measure = () => {
      const selected = tabList.current?.querySelector<HTMLElement>('[aria-selected="true"]');
      if (selected) setBar({ left: selected.offsetLeft, width: selected.offsetWidth });
    };
    measure();
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    if (tabList.current) observer?.observe(tabList.current);
    return () => observer?.disconnect();
  }, [tab, sessions.length, drawings.length, databases.length, files.length]);

  return (
    <div className="project-page">
      <div className="project-main">
        <div className="project-head">
          <div>
            <p className="project-eyebrow">Project</p>
            <h1 tabIndex={-1}>{name}</h1>
          </div>
          <button type="button" className="btn btn-primary" onClick={() => onNewSession(name)}>
            New chat
          </button>
        </div>
        <div ref={tabList} role="tablist" className="project-tabs" aria-label="Project views">
          {tabs.map(([id, label, count]) => (
            <button
              key={id}
              role="tab"
              type="button"
              id={`${tabId}-${id}`}
              aria-controls={`${tabId}-panel`}
              aria-selected={tab === id}
              tabIndex={tab === id ? 0 : -1}
              className="project-tab"
              onClick={() => choose(id)}
              onKeyDown={(event) => {
                const index = tabs.findIndex(([key]) => key === id);
                const next =
                  event.key === "ArrowRight"
                    ? (index + 1) % tabs.length
                    : event.key === "ArrowLeft"
                      ? (index + tabs.length - 1) % tabs.length
                      : event.key === "Home"
                        ? 0
                        : event.key === "End"
                          ? tabs.length - 1
                          : null;
                if (next === null) return;
                event.preventDefault();
                choose(tabs[next][0]);
                const buttons =
                  event.currentTarget.parentElement?.querySelectorAll<HTMLButtonElement>('[role="tab"]');
                buttons?.[next]?.focus();
              }}
            >
              {label} <span className="project-count">{count}</span>
            </button>
          ))}
          <span
            className="project-tab-bar"
            aria-hidden="true"
            style={{ transform: `translateX(${bar.left}px) scaleX(${bar.width})` }}
          />
        </div>
        {error && (
          <div role="alert" className="project-error">
            Could not load project details: {error}
            <button className="btn btn-small" onClick={refresh}>
              Try again
            </button>
          </div>
        )}
        {loading && tab !== "sessions" && (
          <p role="status" className="context-hint">
            Loading project details…
          </p>
        )}
        <div
          key={tab}
          className={`project-panel from-${from}`}
          role="tabpanel"
          id={`${tabId}-panel`}
          aria-labelledby={`${tabId}-${tab}`}
          aria-busy={loading}
        >
          {tab === "sessions" && (
            <ul className="project-list" aria-label="Chats">
              {sessions.length === 0 && (
                <li className="project-empty">Start a session to write this project’s first spec.</li>
              )}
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
              actions={actions}
              clientModules={clientModules}
              hasStudio={hasStudio}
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
              {overview && files.length === 0 && (
                <li className="project-empty">Files added to this project and its sessions appear here.</li>
              )}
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
        <h2>Project context</h2>
        <p className="context-lead">Shared across sessions</p>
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
        <Modal label={viewing.file.shown} onClose={closeFile} width="860px">
          <div className="dialog file-viewer">
            <h2>{viewing.file.shown}</h2>
            {viewing.error && (
              <div role="alert" className="dialog-error">
                {viewing.error}
              </div>
            )}
            {!viewing.content && !viewing.error && <p role="status">Opening file…</p>}
            {viewing.content?.image && <img src={viewing.content.image} alt={viewing.file.shown} />}
            {viewing.content?.text !== undefined && viewing.content?.text !== null && (
              <pre className="file-text">{viewing.content.text}</pre>
            )}
            <div className="dialog-actions">
              <button type="button" className="btn" onClick={closeFile}>
                Close
              </button>
            </div>
          </div>
        </Modal>
      )}
    </div>
  );
}
