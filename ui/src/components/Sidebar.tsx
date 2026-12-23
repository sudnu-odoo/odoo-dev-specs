import type { ProviderUsage } from "../lib/bindings/ProviderUsage";
import UsageStatus from "./UsageStatus";
import { useEffect, useRef, useState, type DragEvent, type ReactNode } from "react";
import { useClosedProjects } from "../app/useClosedProjects";
import type { ProjectInfo, SessionMeta, SessionRef } from "../lib/types";
import { versionLabel } from "../lib/versions";
import { Icon, type IconName } from "./Icon";
import RowMenu from "./RowMenu";

export interface SidebarProps {
  /** Projects; the sessions without a project come as the one named "". */
  projects: ProjectInfo[];
  sessionPosition?: (id: string) => number;
  onReorderProject?: (source: string, target: string, after: boolean) => void;
  onReorderSession?: (source: string, target: string, after: boolean) => void;
  selected: SessionRef | null;
  onSelect: (ref: SessionRef) => void;
  /** Start a session without a project (Ctrl+N). */
  onNewSession: () => void;
  onSearch: () => void;
  onNewProject: () => void;
  onCreateSession: (project: string) => void;
  onDeleteSession: (ref: SessionRef) => void;
  onDeleteProject: (project: string) => void;
  onOpenProjectContext: (project: string) => void;
  onOpenProject: (project: string) => void;
  projectOpen?: string | null;
  /** Put a session in a project ("" = none), by drag and drop. */
  onMoveSession: (ref: SessionRef, project: string) => void;
  onRenameSession: (ref: SessionRef, title: string) => Promise<void>;
  onOpenSettings: () => void;
  databasesOpen?: boolean;
  onOpenDatabases?: () => void;
  skillsOpen?: boolean;
  onOpenSkills?: () => void;
  /** Each AI service's plan usage, for the status bar at the bottom. */
  loadUsage?: (force: boolean) => Promise<ProviderUsage[]>;
  /** Ids of the sessions whose assistant is answering right now. */
  running?: string[];
  /** A setup download still going on; clicking it opens the setup. */
  download?: { label: string; percent: number | null } | null;
  onOpenSetup?: () => void;
  onPinSession: (ref: SessionRef, pinned: boolean) => void;
  onPinProject: (project: string, pinned: boolean) => void;
  /** A project to unfold and scroll to (picked in the search); `at` makes each pick new. */
  reveal?: { project: string; at: number } | null;
}

const PINNED = "\u0000pinned";
const PROJECTS = "\u0000projects";
const SESSIONS = "\u0000sessions";

export const SHOWN = 5;

export default function Sidebar({
  projects,
  sessionPosition,
  onReorderProject,
  onReorderSession,
  selected,
  onSelect,
  onNewSession,
  onSearch,
  onNewProject,
  onCreateSession,
  onDeleteSession,
  onDeleteProject,
  onOpenProjectContext,
  onOpenProject,
  projectOpen = null,
  onMoveSession,
  onRenameSession,
  onOpenSettings,
  databasesOpen = false,
  onOpenDatabases,
  skillsOpen = false,
  onOpenSkills,
  loadUsage,
  download,
  onOpenSetup,
  running = [],
  reveal = null,
  onPinSession,
  onPinProject,
}: SidebarProps) {
  const closed = useClosedProjects();
  // Folded sections share that memory, under names no project can have.
  const fold = closed;
  const tree = useRef<HTMLElement>(null);
  // Projects ("" = the sessions without one) whose every session is listed.
  const [showAll, setShowAll] = useState<Set<string>>(new Set());
  const toggleAll = (key: string) =>
    setShowAll((all) => {
      const next = new Set(all);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  const { open: openProject } = closed;

  // The open session is always in view: its project unfolds and the list scrolls to it.
  const openId = selected?.sessionId;
  const openProjectName = selected?.project;
  useEffect(() => {
    if (!openId) return;
    if (openProjectName) openProject(openProjectName);
    requestAnimationFrame(() =>
      tree.current?.querySelector(".tree-session.active")?.scrollIntoView?.({ block: "nearest" }),
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [openId, openProjectName]);
  useEffect(() => {
    if (!reveal) return;
    openProject(PROJECTS);
    openProject(reveal.project);
    requestAnimationFrame(() =>
      tree.current
        ?.querySelector(`[data-project="${CSS.escape(reveal.project)}"]`)
        ?.scrollIntoView?.({ block: "start" }),
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [reveal]);

  /** Keep the open session visible even when it falls outside the first five. */
  const listed = (sessions: SessionMeta[], key: string) =>
    showAll.has(key) ? sessions : sessions.filter((s, i) => i < SHOWN || s.id === openId);
  const more = (sessions: SessionMeta[], key: string, nested: boolean) =>
    sessions.length > SHOWN && (
      <button className={"side-more" + (nested ? " nested" : "")} onClick={() => toggleAll(key)}>
        {showAll.has(key) ? "Show less" : `Show ${sessions.length - listed(sessions, key).length} more`}
      </button>
    );
  const [dragging, setDragging] = useState<SessionRef | null>(null);
  const [over, setOver] = useState<string | null>(null);
  const [draggingProject, setDraggingProject] = useState<string | null>(null);
  const [insertion, setInsertion] = useState<{ key: string; after: boolean } | null>(null);
  const clearDrag = () => {
    setDragging(null);
    setDraggingProject(null);
    setOver(null);
    setInsertion(null);
  };
  const afterRow = (event: DragEvent) => {
    const bounds = event.currentTarget.getBoundingClientRect();
    return event.clientY > bounds.top + bounds.height / 2;
  };
  // Pinned sessions are listed only in Pinned.
  const loose = (projects.find((p) => p.name === "")?.sessions ?? []).filter((s) => !s.pinned);
  const named = projects.filter((p) => p.name !== "" && !p.pinned);
  const pinnedProjects = projects.filter((p) => p.name !== "" && p.pinned);
  const pinnedSessions = projects
    .flatMap((p) => p.sessions.filter((s) => s.pinned).map((s) => ({ session: s, project: p.name })))
    .sort((a, b) =>
      sessionPosition
        ? sessionPosition(a.session.id) - sessionPosition(b.session.id)
        : b.session.updated_at - a.session.updated_at,
    );

  /** Props that make an element a place to drop a session into `project`. */
  const dropInto = (project: string) => ({
    "data-drop": dragging && dragging.project !== project && over === project ? "true" : undefined,
    onDragOver: (e: DragEvent) => {
      if (draggingProject !== null) {
        if (!project || draggingProject === project || !onReorderProject) return;
        const source = projects.find((p) => p.name === draggingProject);
        const target = projects.find((p) => p.name === project);
        if (!!source?.pinned !== !!target?.pinned) return;
        e.preventDefault();
        e.dataTransfer.dropEffect = "move";
        const header = e.currentTarget.querySelector(".tree-project-header");
        const bounds = header?.getBoundingClientRect() ?? e.currentTarget.getBoundingClientRect();
        setInsertion({ key: `project:${project}`, after: e.clientY > bounds.top + bounds.height / 2 });
        return;
      }
      if (!dragging || dragging.project === project) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = "move";
      setOver(project);
    },
    onDragLeave: (e: DragEvent) => {
      if (!e.currentTarget.contains(e.relatedTarget as Node | null))
        setOver((o) => (o === project ? null : o));
    },
    onDrop: (e: DragEvent) => {
      e.preventDefault();
      if (draggingProject !== null && insertion?.key === `project:${project}`) {
        onReorderProject?.(draggingProject, project, insertion.after);
      } else if (dragging && dragging.project !== project) {
        if (project) closed.open(project);
        onMoveSession(dragging, project);
      }
      clearDrag();
    },
  });

  /** `place`: shown instead of the time, for a pinned session (its project). */
  const row = (s: SessionMeta, project: string, nested: boolean, place?: string) => {
    const ref = { project, sessionId: s.id };
    return (
      <SessionRow
        key={s.id}
        title={s.title}
        meta={sessionMeta(s)}
        when={place ?? ago(s.updated_at)}
        nested={nested}
        pinned={!!s.pinned}
        onPin={() => onPinSession(ref, !s.pinned)}
        working={running.includes(s.id)}
        active={!databasesOpen && !skillsOpen && !projectOpen && selected?.sessionId === s.id}
        onSelect={() => onSelect(ref)}
        onRename={(title) => onRenameSession(ref, title)}
        onDelete={() => onDeleteSession(ref)}
        onDragStart={() => {
          setDragging(ref);
          setDraggingProject(null);
        }}
        onDragEnd={clearDrag}
        insertion={insertion?.key === `session:${s.id}` ? (insertion.after ? "after" : "before") : undefined}
        onDragOver={(event) => {
          if (!dragging || dragging.sessionId === s.id || !onReorderSession) return;
          const source = projects
            .flatMap((p) => p.sessions)
            .find((session) => session.id === dragging.sessionId);
          if (!!source?.pinned !== !!s.pinned || (!s.pinned && dragging.project !== project)) return;
          event.preventDefault();
          event.stopPropagation();
          event.dataTransfer.dropEffect = "move";
          setOver(null);
          setInsertion({ key: `session:${s.id}`, after: afterRow(event) });
        }}
        onDrop={(event) => {
          if (!dragging || insertion?.key !== `session:${s.id}`) return;
          event.preventDefault();
          event.stopPropagation();
          onReorderSession?.(dragging.sessionId, s.id, afterRow(event));
          clearDrag();
        }}
      />
    );
  };

  const project = (p: ProjectInfo) => {
    // Pinned sessions are listed only in Pinned.
    const own = p.sessions.filter((s) => !s.pinned);
    const open = !closed.has(p.name);
    return (
      <div key={p.name} className="tree-project" data-project={p.name} {...dropInto(p.name)}>
        <div
          className="side-row tree-project-header"
          draggable={!!onReorderProject}
          data-reorder={
            insertion?.key === `project:${p.name}` ? (insertion.after ? "after" : "before") : undefined
          }
          onDragStart={(event) => {
            event.stopPropagation();
            event.dataTransfer.effectAllowed = "move";
            event.dataTransfer.setData("text/plain", p.name);
            setDraggingProject(p.name);
            setDragging(null);
          }}
          onDragEnd={clearDrag}
        >
          <button
            className="icon-btn tree-toggle"
            aria-expanded={open}
            aria-label={open ? `Hide sessions of ${p.name}` : `Show sessions of ${p.name}`}
            title={open ? "Hide sessions" : "Show sessions"}
            onClick={() => closed.toggle(p.name)}
          >
            <Icon name={open ? "folder-open" : "folder"} />
          </button>
          <button
            className="side-row-main"
            aria-current={projectOpen === p.name ? "page" : undefined}
            aria-expanded={open}
            title={projectOpen === p.name ? (open ? "Hide sessions" : "Show sessions") : "Open the project"}
            onClick={() => {
              // Like Claude Desktop: the first click opens the project, the next ones
              // fold and unfold its sessions.
              if (projectOpen === p.name) closed.toggle(p.name);
              else {
                closed.open(p.name);
                onOpenProject(p.name);
              }
            }}
          >
            <span className="side-row-label">{p.name}</span>
          </button>
          <RowMenu
            className="side-row-action"
            label={p.name}
            items={[
              {
                text: p.pinned ? "Unpin" : "Pin to the top",
                icon: p.pinned ? "pin-off" : "pin",
                run: () => onPinProject(p.name, !p.pinned),
              },
              {
                text: "New session",
                icon: "plus",
                run: () => {
                  closed.open(p.name);
                  onCreateSession(p.name);
                },
              },
              { text: "Project context", icon: "pencil", run: () => onOpenProjectContext(p.name) },
              { text: "Delete project", icon: "trash", danger: true, run: () => onDeleteProject(p.name) },
            ]}
          />
        </div>
        {open && listed(own, p.name).map((s) => row(s, p.name, true))}
        {open && more(own, p.name, true)}
        {open && own.length === 0 && (
          <p className="tree-empty nested">
            {p.sessions.length ? "All its sessions are pinned." : "No sessions yet."}
          </p>
        )}
      </div>
    );
  };

  return (
    <aside className="sidebar">
      <div className="sidebar-title">
        <span className="brand">Odoo Dev Specs</span>
        <button className="icon-btn" aria-label="Settings" title="Settings" onClick={onOpenSettings}>
          <Icon name="settings" />
        </button>
      </div>
      <div className="side-nav">
        <NavRow icon="compose" label="New session" shortcut="Ctrl N" onClick={onNewSession} />
        <NavRow icon="search" label="Search" shortcut="Ctrl K" onClick={onSearch} />
        {onOpenDatabases && (
          <NavRow icon="database" label="Databases" active={databasesOpen} onClick={onOpenDatabases} />
        )}
        {onOpenSkills && <NavRow icon="wand" label="Skills" active={skillsOpen} onClick={onOpenSkills} />}
      </div>
      <nav className="tree" aria-label="Projects" ref={tree}>
        {(pinnedProjects.length > 0 || pinnedSessions.length > 0) && (
          <div className="tree-pinned" role="group" aria-label="Pinned">
            <SectionTitle title="Pinned" folded={fold.has(PINNED)} onToggle={() => fold.toggle(PINNED)} />
            {!fold.has(PINNED) && (
              <>
                {pinnedProjects.map(project)}
                {pinnedSessions.map(({ session, project: name }) =>
                  row(session, name, false, name || undefined),
                )}
              </>
            )}
          </div>
        )}
        <SectionTitle title="Projects" folded={fold.has(PROJECTS)} onToggle={() => fold.toggle(PROJECTS)}>
          <button className="icon-btn" aria-label="New project" title="New project" onClick={onNewProject}>
            <svg className="icon" width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
              <path d="M3 8h10M8 3v10" fill="none" stroke="currentColor" strokeWidth="2" />
            </svg>
          </button>
        </SectionTitle>
        {!fold.has(PROJECTS) && (
          <>
            {named.length === 0 && <p className="tree-empty">Group a client's sessions in a project.</p>}
            {named.map(project)}
          </>
        )}
        <div className="tree-loose" {...dropInto("")}>
          <SectionTitle title="Sessions" folded={fold.has(SESSIONS)} onToggle={() => fold.toggle(SESSIONS)} />
          {!fold.has(SESSIONS) && (
            <>
              {listed(loose, "").map((s) => row(s, "", false))}
              {more(loose, "", false)}
              {loose.length === 0 &&
                (dragging?.project ? (
                  <p className="tree-empty">Drop here to take it out of its project.</p>
                ) : named.length === 0 ? (
                  <p className="tree-empty">Start with New session, then describe what the client needs.</p>
                ) : null)}
            </>
          )}
        </div>
      </nav>
      {download && (
        <button className="sidebar-download" onClick={onOpenSetup} title="Open the setup">
          <svg className="download-ring" viewBox="0 0 16 16" aria-hidden="true">
            <circle cx="8" cy="8" r="6.5" fill="none" stroke="var(--border)" strokeWidth="2" />
            <circle
              cx="8"
              cy="8"
              r="6.5"
              fill="none"
              stroke="var(--accent)"
              strokeWidth="2"
              strokeLinecap="round"
              strokeDasharray={`${((download.percent ?? 25) / 100) * 40.8} 40.8`}
              transform="rotate(-90 8 8)"
            />
          </svg>
          <span role="status">
            {download.label}
            {download.percent !== null ? ` · ${download.percent}%` : "…"}
          </span>
        </button>
      )}
      {loadUsage && <UsageStatus load={loadUsage} />}
    </aside>
  );
}

function NavRow(props: {
  icon: IconName;
  label: string;
  shortcut?: string;
  active?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      className={"side-row side-row-main" + (props.active ? " active" : "")}
      aria-label={props.shortcut ? `${props.label} ${props.shortcut}` : props.label}
      aria-current={props.active ? "page" : undefined}
      onClick={props.onClick}
    >
      <Icon name={props.icon} />
      <span className="side-row-label">{props.label}</span>
      {props.shortcut && <kbd>{props.shortcut}</kbd>}
    </button>
  );
}

/** A section's title: click it to fold the section away (remembered). */
function SectionTitle({
  title,
  folded,
  onToggle,
  children,
}: {
  title: string;
  folded: boolean;
  onToggle: () => void;
  children?: ReactNode;
}) {
  return (
    <div className="side-section">
      <button className="side-section-toggle" aria-expanded={!folded} onClick={onToggle}>
        {title}
        <span className="side-section-chevron" data-folded={folded || undefined}>
          <Icon name="chevron" size={14} />
        </span>
      </button>
      {children}
    </div>
  );
}

interface SessionRowProps {
  title: string;
  /** "Online · 19.2 · 2h": the client's hosting and version, and when last used. */
  meta: string;
  /** How long ago it was used: "2h". */
  when: string | null;
  /** Inside a project: indented under its name. */
  nested: boolean;
  pinned: boolean;
  onPin: () => void;
  working: boolean;
  active: boolean;
  onSelect: () => void;
  onRename: (title: string) => Promise<void>;
  onDelete: () => void;
  onDragStart: () => void;
  onDragEnd: () => void;
  onDragOver: (event: DragEvent) => void;
  onDrop: (event: DragEvent) => void;
  insertion?: "before" | "after";
}

function SessionRow(p: SessionRowProps) {
  const { title, meta, when, nested, working, active, onSelect, onRename, onDelete } = p;
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(title);
  // Enter closes the field, which may also fire blur: finish each edit only once.
  const finished = useRef(false);
  const className = "side-row tree-session" + (nested ? " nested" : "") + (active ? " active" : "");

  function startEditing() {
    finished.current = false;
    setDraft(title);
    setEditing(true);
  }

  function cancel() {
    finished.current = true;
    setEditing(false);
  }

  function commit() {
    if (finished.current) return;
    finished.current = true;
    setEditing(false);
    const next = draft.trim();
    if (next && next !== title) onRename(next).catch(() => {});
  }

  if (editing) {
    return (
      <div className={className}>
        <input
          className="tree-session-input"
          aria-label="Session name"
          autoFocus
          value={draft}
          onFocus={(e) => e.target.select()}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => {
            if (e.key === "Enter") commit();
            if (e.key === "Escape") cancel();
          }}
        />
      </div>
    );
  }
  return (
    <div
      className={className}
      draggable
      data-reorder={p.insertion}
      onDragOver={p.onDragOver}
      onDrop={p.onDrop}
      onDragStart={(e) => {
        e.stopPropagation();
        e.dataTransfer.effectAllowed = "move";
        e.dataTransfer.setData("text/plain", title);
        p.onDragStart();
      }}
      onDragEnd={p.onDragEnd}
    >
      <button
        className="side-row-main"
        aria-label={title}
        aria-current={active ? "true" : undefined}
        title={meta ? `${title}\n${meta}` : title}
        onClick={onSelect}
        onDoubleClick={startEditing}
      >
        {!nested && <Icon name="chat" />}
        <span className="side-row-label">{title}</span>
      </button>
      {working ? (
        <span className="spinner spinner-small" role="status" aria-label="Working" />
      ) : (
        when && <small className="side-row-hint">{when}</small>
      )}
      <RowMenu
        className="side-row-action"
        label={title}
        items={[
          { text: p.pinned ? "Unpin" : "Pin to the top", icon: p.pinned ? "pin-off" : "pin", run: p.onPin },
          { text: "Rename", icon: "pencil", run: startEditing },
          { text: "Delete", icon: "trash", danger: true, run: onDelete },
        ]}
      />
    </div>
  );
}

/** "Online · 19.2 · 2h": hosting and version when chosen, and how long ago it was used. */
function sessionMeta(s: SessionMeta): string {
  const hosting = s.hosting === "online" ? "Online" : s.hosting === "sh" ? "Odoo.sh" : null;
  return [hosting, s.version ? versionLabel(s.version) : null, ago(s.updated_at)].filter(Boolean).join(" · ");
}

/** "now", "5m", "2h", "3d" since a time in ms; nothing when unknown. */
function ago(ms: number): string | null {
  if (!ms) return null;
  const minutes = Math.floor((Date.now() - ms) / 60_000);
  if (minutes < 1) return "now";
  if (minutes < 60) return `${minutes}m`;
  if (minutes < 24 * 60) return `${Math.floor(minutes / 60)}h`;
  return `${Math.floor(minutes / (24 * 60))}d`;
}
