import RowMenu from "./RowMenu";
import { useRef, useState, type PointerEvent, type KeyboardEvent, type FocusEvent } from "react";
import type { Databases, DatabaseBusy } from "../app/useDatabases";
import { appsText, sizeText, usedText } from "../lib/odooApps";
import type { DatabaseInfo } from "../lib/types";
import NewDatabaseDialog, { Dialog } from "./NewDatabaseDialog";

export interface DatabasesPageProps {
  dbs: Databases;
  /** Database name -> how many sessions use it. */
  usage: Record<string, number>;
  defaultVersion?: string;
  /** The Odoo versions on this computer. */
  versions?: string[];
  /** Manage the client modules and Studio export of a database outside projects. */
  onCustomize?: (database: string) => void;
  /** Add a module folder or a Studio export to several databases outside projects at once. */
  onAddCustomization?: (databases: string[], kind: "clientModules" | "studio") => void;
}

const selectFocus = {
  onPointerDown: (event: PointerEvent<HTMLSelectElement>) =>
    event.currentTarget.setAttribute("data-pointer-focus", ""),
  onKeyDown: (event: KeyboardEvent<HTMLSelectElement>) =>
    event.currentTarget.removeAttribute("data-pointer-focus"),
  onBlur: (event: FocusEvent<HTMLSelectElement>) => event.currentTarget.removeAttribute("data-pointer-focus"),
};

const PAGE_SIZE = 20;

const BUSY_TEXT: Record<DatabaseBusy, string> = {
  starting: "Starting…",
  stopping: "Stopping…",
  copying: "Copying…",
  resetting: "Resetting…",
  deleting: "Deleting…",
  installing: "Installing…",
};

export default function DatabasesPage({
  dbs,
  usage,
  defaultVersion = "19.0",
  versions,
  onCustomize,
  onAddCustomization,
}: DatabasesPageProps) {
  const [selected, setSelected] = useState<string[]>([]);
  const container = useRef<HTMLElement>(null);
  const [creatingForm, setCreatingForm] = useState(false);
  const [asking, setAsking] = useState<{ kind: "rename" | "duplicate"; db: DatabaseInfo } | null>(null);
  const [query, setQuery] = useState("");
  const [version, setVersion] = useState("");
  const [status, setStatus] = useState("");
  const [sort, setSort] = useState("recent");
  const [page, setPage] = useState(0);
  const words = query.toLowerCase().trim().split(/\s+/).filter(Boolean);
  const availableVersions = [...new Set(dbs.databases.map((db) => db.version).filter(Boolean))].sort((a, b) =>
    b.localeCompare(a, undefined, { numeric: true }),
  );
  const filtered = dbs.databases
    .filter((db) => {
      const text =
        `${db.label} ${db.name} ${db.version} ${appsText(db.modules)} ${db.enterprise ? "Enterprise" : "Community"}`.toLowerCase();
      return (
        words.every((word) => text.includes(word)) &&
        (!version || db.version === version) &&
        (!status || db.running === (status === "running"))
      );
    })
    .sort((a, b) => {
      if (sort === "name")
        return a.label.localeCompare(b.label, undefined, { numeric: true }) || a.name.localeCompare(b.name);
      if (sort === "version")
        return (
          b.version.localeCompare(a.version, undefined, { numeric: true }) || a.label.localeCompare(b.label)
        );
      return b.lastUsed - a.lastUsed || a.name.localeCompare(b.name);
    });
  const currentPage = Math.min(page, Math.max(0, Math.ceil(filtered.length / PAGE_SIZE) - 1));
  const start = currentPage * PAGE_SIZE;
  const shown = filtered.slice(start, start + PAGE_SIZE);
  const hasFilters = !!(query || version || status);
  function clearFilters() {
    setQuery("");
    setVersion("");
    setStatus("");
    setPage(0);
  }

  return (
    <section ref={container} className="databases" aria-labelledby="databases-title">
      <header className="databases-header">
        <div>
          <h2 id="databases-title">Databases</h2>
          <p className="settings-lead">Manage local Odoo databases for your chats and screenshots.</p>
        </div>
        <button className="btn btn-primary" onClick={() => setCreatingForm(true)} disabled={dbs.creating}>
          New database
        </button>
      </header>

      {dbs.error && (
        <div role="alert" className="banner-error">
          {dbs.error}
          <button className="icon-btn" aria-label="Dismiss" onClick={dbs.dismissError}>
            ×
          </button>
        </div>
      )}
      {dbs.creating && (
        <div role="status" className="databases-progress">
          <span className="spinner" aria-hidden="true" /> Creating the database… The first one of an Odoo
          version takes a few minutes.
        </div>
      )}

      <div className="database-controls">
        <div className="database-filters">
          <label className="database-search">
            <span className="sr-only">Search databases</span>
            <input
              type="search"
              value={query}
              placeholder="Search names, apps or database IDs…"
              onChange={(e) => {
                setQuery(e.target.value);
                setPage(0);
              }}
            />
          </label>
          <label>
            <span className="sr-only">Filter by Odoo version</span>
            <select
              {...selectFocus}
              value={version}
              onChange={(e) => {
                setVersion(e.target.value);
                setPage(0);
              }}
            >
              <option value="">All versions</option>
              {availableVersions.map((v) => (
                <option key={v} value={v}>
                  Odoo {v}
                </option>
              ))}
            </select>
          </label>
          <label>
            <span className="sr-only">Filter by status</span>
            <select
              {...selectFocus}
              value={status}
              onChange={(e) => {
                setStatus(e.target.value);
                setPage(0);
              }}
            >
              <option value="">All statuses</option>
              <option value="running">Running</option>
              <option value="stopped">Stopped</option>
            </select>
          </label>
          <label>
            <span className="sr-only">Sort databases</span>
            <select
              {...selectFocus}
              value={sort}
              onChange={(e) => {
                setSort(e.target.value);
                setPage(0);
              }}
            >
              <option value="recent">Recently used</option>
              <option value="name">Name</option>
              <option value="version">Odoo version</option>
            </select>
          </label>
        </div>
        <div className="database-results">
          <h3>
            Your databases <span className="project-count">{dbs.databases.length}</span>
          </h3>
          <span aria-live="polite">
            {hasFilters
              ? `${filtered.length} matching`
              : `${dbs.databases.filter((db) => db.running).length} running`}
          </span>
          {hasFilters && (
            <button className="btn btn-quiet btn-small" onClick={clearFilters}>
              Clear filters
            </button>
          )}
        </div>
      </div>
      {dbs.databases.length === 0 ? (
        <div className="sheet-empty-state">
          <p>No databases yet.</p>
          <p className="settings-muted">Create a database, then use it in a chat.</p>
        </div>
      ) : filtered.length === 0 ? (
        <div className="sheet-empty-state">
          <p>No matching databases.</p>
          <p className="settings-muted">Try another name, app or version, or clear your filters.</p>
        </div>
      ) : (
        renderList(shown)
      )}
      {filtered.length > PAGE_SIZE && (
        <nav className="database-pagination" aria-label="Database pages">
          <span>
            {start + 1}–{Math.min(start + PAGE_SIZE, filtered.length)} of {filtered.length}
          </span>
          <button
            className="btn btn-small"
            disabled={currentPage === 0}
            onClick={() => {
              setPage(currentPage - 1);
              container.current?.scrollTo?.({ top: 0 });
            }}
          >
            Previous
          </button>
          <button
            className="btn btn-small"
            disabled={start + PAGE_SIZE >= filtered.length}
            onClick={() => {
              setPage(currentPage + 1);
              container.current?.scrollTo?.({ top: 0 });
            }}
          >
            Next
          </button>
        </nav>
      )}

      {creatingForm && (
        <NewDatabaseDialog
          defaultVersion={defaultVersion}
          versions={versions}
          formFor={dbs.formFor}
          onCancel={() => setCreatingForm(false)}
          onCreate={(db) => {
            setCreatingForm(false);
            dbs.create(db);
          }}
        />
      )}
      {asking && (
        <NameDialog
          title={asking.kind === "rename" ? "Rename database" : "Duplicate database"}
          action={asking.kind === "rename" ? "Rename" : "Duplicate"}
          initial={asking.kind === "rename" ? asking.db.label : `${asking.db.label} (copy)`}
          onCancel={() => setAsking(null)}
          onDone={(label) => {
            const { kind, db } = asking;
            setAsking(null);
            if (kind === "rename") dbs.rename(db, label);
            else dbs.duplicate(db, label);
          }}
        />
      )}
    </section>
  );

  // A plain function, not a component: rows (and their open menus) survive re-renders.
  function renderList(items: DatabaseInfo[]) {
    // Project databases get their customizations from the project, so only
    // databases outside projects can be selected for them here.
    const selectable = items.filter((db) => !dbs.owners[db.name]).map((db) => db.name);
    const chosen = selected.filter((name) => selectable.includes(name));
    const allChosen = selectable.length > 0 && chosen.length === selectable.length;
    const toggle = (name: string) =>
      setSelected((s) => (s.includes(name) ? s.filter((n) => n !== name) : [...s, name]));
    return (
      <>
        {chosen.length > 0 && onAddCustomization && (
          <div className="list-selection" role="toolbar" aria-label="Selected databases">
            <span>
              <b>{chosen.length}</b> selected
            </span>
            <button type="button" className="btn" onClick={() => onAddCustomization(chosen, "clientModules")}>
              Add client modules
            </button>
            <button type="button" className="btn" onClick={() => onAddCustomization(chosen, "studio")}>
              Add Studio export
            </button>
            <button type="button" className="btn-link list-selection-clear" onClick={() => setSelected([])}>
              Clear
            </button>
          </div>
        )}
        <table className="odoo-list databases-list">
          <thead>
            <tr>
              <th className="odoo-list-check">
                <input
                  type="checkbox"
                  aria-label="Select all databases outside projects"
                  checked={allChosen}
                  disabled={selectable.length === 0}
                  onChange={() => setSelected(allChosen ? [] : selectable)}
                />
              </th>
              <th>Name</th>
              <th>Project</th>
              <th>Version</th>
              <th>Apps</th>
              <th>Status</th>
              <th>Last used</th>
              <th className="odoo-list-number">Chats</th>
              <th aria-label="Actions" />
            </tr>
          </thead>
          <tbody>
            {items.map((db) => (
              <DatabaseRow
                key={db.name}
                db={db}
                usedBy={usage[db.name] ?? 0}
                project={dbs.owners[db.name] ?? null}
                busy={dbs.busy[db.name]}
                checked={chosen.includes(db.name)}
                onToggle={() => toggle(db.name)}
                onCustomize={onCustomize && !dbs.owners[db.name] ? () => onCustomize(db.name) : undefined}
                onOpen={() => dbs.open(db)}
                onStop={() => dbs.stop(db)}
                onRename={() => setAsking({ kind: "rename", db })}
                onDuplicate={() => setAsking({ kind: "duplicate", db })}
                onReset={() => dbs.reset(db)}
                onDelete={() => dbs.remove(db, usage[db.name] ?? 0)}
              />
            ))}
          </tbody>
        </table>
      </>
    );
  }
}

interface RowProps {
  db: DatabaseInfo;
  usedBy: number;
  /** The project it belongs to, if any. */
  project: string | null;
  busy?: DatabaseBusy;
  checked: boolean;
  onToggle: () => void;
  onCustomize?: () => void;
  onOpen: () => void;
  onStop: () => void;
  onRename: () => void;
  onDuplicate: () => void;
  onReset: () => void;
  onDelete: () => void;
}

function DatabaseRow({
  db,
  usedBy,
  project,
  busy,
  checked,
  onToggle,
  onCustomize,
  onOpen,
  onStop,
  onRename,
  onDuplicate,
  onReset,
  onDelete,
}: RowProps) {
  const displayLabel = db.label === "Auto" ? db.name : db.label;
  return (
    <tr
      aria-label={displayLabel}
      aria-busy={!!busy || undefined}
      className={checked ? "selected" : undefined}
    >
      <td className="odoo-list-check">
        <input
          type="checkbox"
          aria-label={`Select ${displayLabel}`}
          title={project ? "Its client modules come from the project" : undefined}
          checked={checked}
          disabled={!!project}
          onChange={onToggle}
        />
      </td>
      <td>
        <span className="database-label" title={displayLabel}>
          {displayLabel}
        </span>
        {displayLabel !== db.name && (
          <small className="database-id" title={db.name}>
            {db.name}
          </small>
        )}
      </td>
      <td>{project ?? <span className="settings-muted">None</span>}</td>
      <td>
        {db.version || "Unknown"} {db.enterprise ? "Enterprise" : "Community"}
      </td>
      <td className="database-apps" title={appsText(db.modules)}>
        {appsText(db.modules)}
      </td>
      <td>
        <span className="database-dot" data-running={db.running} aria-hidden="true" />{" "}
        {busy ? BUSY_TEXT[busy] : db.running ? "Running" : "Stopped"}
      </td>
      <td title={sizeText(db.sizeBytes)}>{usedText(db.lastUsed)}</td>
      <td className="odoo-list-number">{usedBy}</td>
      <td>
        <div className="database-actions">
          <button className="btn btn-small" onClick={onOpen} disabled={!!busy} title="Open in your browser">
            Open
          </button>
          {db.running && (
            <button className="btn btn-small" onClick={onStop} disabled={!!busy}>
              Stop
            </button>
          )}
          <RowMenu
            label={db.label}
            disabled={!!busy}
            items={[
              ...(onCustomize ? [{ text: "Client modules and Studio…", run: onCustomize }] : []),
              { text: "Rename", run: onRename },
              { text: "Duplicate", run: onDuplicate },
              { text: "Reset to fresh", run: onReset },
              { text: "Delete", run: onDelete, danger: true },
            ]}
          />
        </div>
      </td>
    </tr>
  );
}

function NameDialog({
  title,
  action,
  initial,
  onCancel,
  onDone,
}: {
  title: string;
  action: string;
  initial: string;
  onCancel: () => void;
  onDone: (label: string) => void;
}) {
  const [label, setLabel] = useState(initial);
  return (
    <Dialog title={title} onClose={onCancel}>
      <form
        className="dialog-form"
        onSubmit={(e) => {
          e.preventDefault();
          if (label.trim()) onDone(label.trim());
        }}
        onKeyDown={(e) => e.key === "Escape" && onCancel()}
      >
        <label className="dialog-field">
          <span>Name</span>
          <input
            autoFocus
            value={label}
            onFocus={(e) => e.target.select()}
            onChange={(e) => setLabel(e.target.value)}
          />
        </label>
        <div className="dialog-actions">
          <button type="button" className="btn" onClick={onCancel}>
            Cancel
          </button>
          <button type="submit" className="btn btn-primary" disabled={!label.trim()}>
            {action}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
