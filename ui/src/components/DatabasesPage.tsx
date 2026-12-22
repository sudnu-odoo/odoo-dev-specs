import { useRef, useState } from "react";
import type { Databases, DatabaseBusy } from "../app/useDatabases";
import { appsText, sizeText, usedText } from "../lib/odooApps";
import type { DatabaseInfo } from "../lib/types";
import ConfirmDialog from "./ConfirmDialog";
import FacetSearch, { matchesFacets, type Facet } from "./FacetSearch";
import { Icon } from "./Icon";
import NewDatabaseDialog, { Dialog } from "./NewDatabaseDialog";
import RowMenu from "./RowMenu";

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

const PAGE_SIZE = 20;

const BUSY_TEXT: Record<DatabaseBusy, string> = {
  starting: "Starting…",
  stopping: "Stopping…",
  copying: "Copying…",
  resetting: "Resetting…",
  deleting: "Deleting…",
  installing: "Installing…",
};

const SEARCH_FIELDS = [
  { key: "name", label: "Name" },
  { key: "project", label: "Project" },
  { key: "version", label: "Version" },
  { key: "app", label: "Apps" },
  { key: "status", label: "Status" },
];

type SortKey = "name" | "version" | "lastUsed";
type Asking =
  | { kind: "rename" | "duplicate" | "reset"; db: DatabaseInfo }
  | { kind: "delete"; dbs: DatabaseInfo[] };

const displayLabel = (db: DatabaseInfo) => (db.label === "Auto" ? db.name : db.label);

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
  const [asking, setAsking] = useState<Asking | null>(null);
  const [facets, setFacets] = useState<Facet[]>([]);
  const [sort, setSort] = useState<{ key: SortKey; up: boolean }>({ key: "lastUsed", up: false });
  const [page, setPage] = useState(0);

  const fieldText = (db: DatabaseInfo, field: string) => {
    switch (field) {
      case "name":
        return `${db.label} ${db.name}`;
      case "project":
        return dbs.owners[db.name] ?? "";
      case "version":
        return `${db.version} ${db.enterprise ? "Enterprise" : "Community"}`;
      case "app":
        return `${appsText(db.modules)} ${db.modules.join(" ")}`;
      case "status":
        return db.running ? "Running" : "Stopped";
      default:
        return "";
    }
  };
  const order = (a: DatabaseInfo, b: DatabaseInfo) => {
    const by =
      sort.key === "name"
        ? displayLabel(a).localeCompare(displayLabel(b), undefined, { numeric: true })
        : sort.key === "version"
          ? a.version.localeCompare(b.version, undefined, { numeric: true })
          : a.lastUsed - b.lastUsed;
    return (sort.up ? by : -by) || a.name.localeCompare(b.name);
  };
  const filtered = dbs.databases
    .filter((db) => matchesFacets(facets, (field) => fieldText(db, field)))
    .sort(order);
  const currentPage = Math.min(page, Math.max(0, Math.ceil(filtered.length / PAGE_SIZE) - 1));
  const start = currentPage * PAGE_SIZE;
  const shown = filtered.slice(start, start + PAGE_SIZE);
  const goTo = (next: number) => {
    setPage(next);
    container.current?.scrollTo?.({ top: 0 });
  };
  const sortBy = (key: SortKey) => {
    setSort((s) => (s.key === key ? { key, up: !s.up } : { key, up: key === "name" }));
    setPage(0);
  };

  const chosen = dbs.databases.filter((db) => selected.includes(db.name));
  // Project databases get their customizations from the project.
  const outsideProjects = chosen.every((db) => !dbs.owners[db.name]);
  const allShownChosen = shown.length > 0 && shown.every((db) => selected.includes(db.name));
  const toggle = (name: string) =>
    setSelected((s) => (s.includes(name) ? s.filter((n) => n !== name) : [...s, name]));
  const usedBy = (list: DatabaseInfo[]) => list.reduce((n, db) => n + (usage[db.name] ?? 0), 0);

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
        <FacetSearch
          label="Search databases"
          placeholder="Search…"
          fields={SEARCH_FIELDS}
          facets={facets}
          onChange={(next) => {
            setFacets(next);
            setPage(0);
          }}
        />
        {filtered.length > PAGE_SIZE && (
          <nav className="database-pager" aria-label="Database pages">
            <span>
              {start + 1}–{Math.min(start + PAGE_SIZE, filtered.length)} / {filtered.length}
            </span>
            <button
              type="button"
              className="icon-btn"
              aria-label="Previous"
              disabled={currentPage === 0}
              onClick={() => goTo(currentPage - 1)}
            >
              <Icon name="chevron" size={16} />
            </button>
            <button
              type="button"
              className="icon-btn"
              aria-label="Next"
              disabled={start + PAGE_SIZE >= filtered.length}
              onClick={() => goTo(currentPage + 1)}
            >
              <Icon name="chevron" size={16} />
            </button>
          </nav>
        )}
      </div>

      <div className="list-control">
        {chosen.length > 0 ? (
          <div className="list-selection" role="toolbar" aria-label="Selected databases">
            <button
              type="button"
              className="list-selection-count"
              aria-label="Clear selection"
              onClick={() => setSelected([])}
            >
              {chosen.length} selected <span aria-hidden="true">✕</span>
            </button>
            <button type="button" className="btn" onClick={() => chosen.forEach((db) => void dbs.start(db))}>
              <Icon name="play" size={14} /> Start
            </button>
            <button
              type="button"
              className="btn"
              onClick={() => chosen.filter((db) => db.running).forEach((db) => void dbs.stop(db))}
            >
              <Icon name="stop" size={14} /> Stop
            </button>
            {onAddCustomization && outsideProjects && (
              <>
                <button
                  type="button"
                  className="btn"
                  onClick={() => onAddCustomization(selected, "clientModules")}
                >
                  <Icon name="code" size={14} /> Add client modules
                </button>
                <button type="button" className="btn" onClick={() => onAddCustomization(selected, "studio")}>
                  <Icon name="wand" size={14} /> Add Studio export
                </button>
              </>
            )}
            <button
              type="button"
              className="btn btn-danger"
              onClick={() => setAsking({ kind: "delete", dbs: chosen })}
            >
              <Icon name="trash" size={14} /> Delete
            </button>
          </div>
        ) : (
          <span className="list-count" aria-live="polite">
            {facets.length
              ? `${filtered.length} matching`
              : `${dbs.databases.length} database${dbs.databases.length === 1 ? "" : "s"}, ${
                  dbs.databases.filter((db) => db.running).length
                } running`}
          </span>
        )}
      </div>

      {dbs.databases.length === 0 ? (
        <div className="sheet-empty-state">
          <p>No databases yet.</p>
          <p className="settings-muted">Create a database, then use it in a chat.</p>
        </div>
      ) : filtered.length === 0 ? (
        <div className="sheet-empty-state">
          <p>No matching databases.</p>
          <p className="settings-muted">Try another search, or remove a filter.</p>
          <button type="button" className="btn btn-quiet btn-small" onClick={() => setFacets([])}>
            Clear filters
          </button>
        </div>
      ) : (
        <table className="odoo-list databases-list">
          <thead>
            <tr>
              <th className="odoo-list-check">
                <input
                  type="checkbox"
                  aria-label="Select all databases"
                  checked={allShownChosen}
                  onChange={() =>
                    setSelected(
                      allShownChosen
                        ? selected.filter((n) => !shown.some((db) => db.name === n))
                        : [...new Set([...selected, ...shown.map((db) => db.name)])],
                    )
                  }
                />
              </th>
              <SortHeader label="Name" by="name" sort={sort} onSort={sortBy} />
              <th>Project</th>
              <SortHeader label="Version" by="version" sort={sort} onSort={sortBy} />
              <th>Apps</th>
              <SortHeader label="Last used" by="lastUsed" sort={sort} onSort={sortBy} />
              <th className="odoo-list-number">Sessions</th>
              <th className="odoo-list-actions" aria-label="Actions" />
            </tr>
          </thead>
          <tbody>
            {shown.map((db) => (
              <DatabaseRow
                key={db.name}
                db={db}
                usedBy={usage[db.name] ?? 0}
                project={dbs.owners[db.name] ?? null}
                busy={dbs.busy[db.name]}
                checked={selected.includes(db.name)}
                onToggle={() => toggle(db.name)}
                onCustomize={onCustomize && !dbs.owners[db.name] ? () => onCustomize(db.name) : undefined}
                onStart={() => dbs.start(db)}
                onOpen={() => dbs.open(db)}
                onStop={() => dbs.stop(db)}
                onRename={() => setAsking({ kind: "rename", db })}
                onDuplicate={() => setAsking({ kind: "duplicate", db })}
                onReset={() => setAsking({ kind: "reset", db })}
                onDelete={() => setAsking({ kind: "delete", dbs: [db] })}
              />
            ))}
          </tbody>
        </table>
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
      {(asking?.kind === "rename" || asking?.kind === "duplicate") && (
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
      {asking?.kind === "reset" && (
        <ConfirmDialog
          title="Reset database?"
          message={`${displayLabel(asking.db)} goes back to a fresh database. Everything changed in it is lost.`}
          action="Reset"
          danger
          onCancel={() => setAsking(null)}
          onConfirm={() => {
            const { db } = asking;
            setAsking(null);
            void dbs.reset(db);
          }}
        />
      )}
      {asking?.kind === "delete" && (
        <ConfirmDialog
          title={asking.dbs.length === 1 ? "Delete database?" : "Delete databases?"}
          message={`${
            asking.dbs.length === 1 ? displayLabel(asking.dbs[0]) : `${asking.dbs.length} databases`
          } and all ${asking.dbs.length === 1 ? "its" : "their"} data will be deleted. This cannot be undone.${
            usedBy(asking.dbs)
              ? ` ${usedBy(asking.dbs)} session${usedBy(asking.dbs) > 1 ? "s use" : " uses"} ${
                  asking.dbs.length === 1 ? "it" : "them"
                } and will get a fresh database instead.`
              : ""
          }`}
          action="Delete"
          danger
          onCancel={() => setAsking(null)}
          onConfirm={() => {
            const { dbs: doomed } = asking;
            setAsking(null);
            setSelected((s) => s.filter((n) => !doomed.some((db) => db.name === n)));
            doomed.forEach((db) => void dbs.remove(db));
          }}
        />
      )}
    </section>
  );
}

function SortHeader({
  label,
  by,
  sort,
  onSort,
}: {
  label: string;
  by: SortKey;
  sort: { key: SortKey; up: boolean };
  onSort: (key: SortKey) => void;
}) {
  const active = sort.key === by;
  return (
    <th aria-sort={active ? (sort.up ? "ascending" : "descending") : undefined}>
      <button type="button" className="odoo-list-sort" onClick={() => onSort(by)}>
        {label}
        <span className="odoo-list-sort-arrow" data-up={active && sort.up} aria-hidden="true">
          {active && <Icon name="chevron" size={12} />}
        </span>
      </button>
    </th>
  );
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
  onStart: () => void;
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
  onStart,
  onOpen,
  onStop,
  onRename,
  onDuplicate,
  onReset,
  onDelete,
}: RowProps) {
  const label = displayLabel(db);
  return (
    <tr aria-label={label} aria-busy={!!busy || undefined} className={checked ? "selected" : undefined}>
      <td className="odoo-list-check">
        <input type="checkbox" aria-label={`Select ${label}`} checked={checked} onChange={onToggle} />
      </td>
      <td>
        <span className="odoo-list-name-cell">
          <span className="database-label" title={label}>
            {label}
          </span>
          {label !== db.name && (
            <small className="database-id" title={db.name}>
              {db.name}
            </small>
          )}
        </span>
      </td>
      <td>{project ?? <span className="context-hint">—</span>}</td>
      <td>
        <span className="odoo-list-version">
          <span
            className="database-dot"
            data-running={db.running ? "true" : undefined}
            title={db.running ? "Running" : "Stopped"}
          />
          {db.version || "Unknown"} {db.enterprise ? "Enterprise" : "Community"}
          {busy && <span className="context-hint">{BUSY_TEXT[busy]}</span>}
          <span className="sr-only">{db.running ? "Running" : "Stopped"}</span>
        </span>
      </td>
      <td className="database-apps" title={appsText(db.modules)}>
        {appsText(db.modules) || <span className="context-hint">—</span>}
      </td>
      <td className="context-hint" title={sizeText(db.sizeBytes)}>
        {usedText(db.lastUsed)}
      </td>
      <td className="odoo-list-number">{usedBy}</td>
      <td className="odoo-list-actions">
        <RowMenu
          label={label}
          disabled={!!busy}
          items={[
            db.running
              ? { text: "Stop", icon: "stop" as const, run: onStop }
              : { text: "Start", icon: "play" as const, run: onStart },
            { text: "Open in browser", icon: "external" as const, run: onOpen },
            ...(onCustomize
              ? [{ text: "Client modules and Studio…", icon: "code" as const, run: onCustomize }]
              : []),
            { text: "Rename", icon: "pencil" as const, run: onRename },
            { text: "Duplicate", icon: "copy" as const, run: onDuplicate },
            { text: "Reset to fresh", icon: "reset" as const, run: onReset },
            { text: "Delete", icon: "trash" as const, run: onDelete, danger: true },
          ]}
        />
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
