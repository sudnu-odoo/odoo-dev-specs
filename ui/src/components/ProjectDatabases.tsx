import { useCallback, useEffect, useState } from "react";
import NewDatabaseDialog, { type Included } from "./NewDatabaseDialog";
import ProjectDatabaseDetails from "./ProjectDatabaseDetails";
import { stateLabel, stateTone, summarize } from "../lib/moduleStates";
import type { DatabaseForm, NewDatabase } from "../lib/types";
import type { Customization } from "../lib/bindings/Customization";
import type { NewProjectDatabase } from "../lib/bindings/NewProjectDatabase";
import type { ProjectDatabase } from "../lib/bindings/ProjectDatabase";
import type { VersionGuess } from "../lib/bindings/VersionGuess";

export interface ProjectDatabaseActions {
  projectDatabases: (project: string) => Promise<ProjectDatabase[]>;
  databaseForm: (version: string) => Promise<DatabaseForm>;
  createProjectDatabase: (project: string, database: NewProjectDatabase) => Promise<string>;
  setDefaultDatabase: (project: string, database: string) => Promise<void>;
  installCustomization: (project: string, databases: string[], customization: Customization) => Promise<void>;
  clientModulesVersion: (project: string) => Promise<VersionGuess>;
  /** Start the database and open it in the browser. */
  openDatabase: (name: string) => Promise<void>;
  stopDatabase: (name: string) => Promise<void>;
}

export interface ProjectDatabasesProps {
  project: string;
  actions: ProjectDatabaseActions;
  /** How many client modules the project has, and whether it has a Studio export. */
  clientModules: number;
  hasStudio: boolean;
  defaultVersion: string;
  versions?: string[];
  /** After a database was made or changed. */
  onChanged: () => void;
}

/** The project's databases as a list: what each has installed, made and batch-updated here. */
export default function ProjectDatabases({
  project,
  actions,
  clientModules,
  hasStudio,
  defaultVersion,
  versions,
  onChanged,
}: ProjectDatabasesProps) {
  const [databases, setDatabases] = useState<ProjectDatabase[] | null>(null);
  const [selected, setSelected] = useState<string[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [suggested, setSuggested] = useState(defaultVersion);
  const [viewing, setViewing] = useState<string | null>(null);

  const reload = useCallback(() => {
    actions
      .projectDatabases(project)
      .then(setDatabases)
      .catch((e) => setError(String(e)));
  }, [actions, project]);
  useEffect(reload, [reload]);
  useEffect(() => {
    actions
      .clientModulesVersion(project)
      .then((guess) => guess.kind === "one" && setSuggested(guess.versions))
      .catch(() => {});
  }, [actions, project]);

  async function run(label: string, work: () => Promise<void>) {
    setBusy(label);
    setError(null);
    try {
      await work();
      onChanged();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
      reload();
    }
  }

  const install = (names: string[], customization: Customization) =>
    run("install", () => actions.installCustomization(project, names, customization));

  const create = (db: NewDatabase, included: Included) =>
    run("create", async () => {
      await actions.createProjectDatabase(project, {
        label: db.label,
        version: db.version,
        enterprise: db.enterprise,
        demoData: db.demoData,
        apps: db.modules,
        clientModules: included.clientModules,
        studio: included.studio,
      });
    });

  const shown = databases ?? [];
  const current = shown.find((d) => d.name === viewing);
  if (current) {
    return (
      <ProjectDatabaseDetails
        database={current}
        project={project}
        busy={busy}
        error={error}
        onBack={() => setViewing(null)}
        onOpen={() => run("open", () => actions.openDatabase(current.name))}
        onInstall={(customization) => install([current.name], customization)}
      />
    );
  }

  const allSelected = shown.length > 0 && selected.length === shown.length;
  const toggle = (name: string) =>
    setSelected((s) => (s.includes(name) ? s.filter((n) => n !== name) : [...s, name]));

  return (
    <div className="project-databases">
      {selected.length > 0 ? (
        <div className="list-selection" role="toolbar" aria-label="Selected databases">
          <span>
            <b>{selected.length}</b> selected
          </span>
          {clientModules > 0 && (
            <button
              type="button"
              className="btn"
              disabled={busy !== null}
              onClick={() => install(selected, "clientModules")}
            >
              Install client modules
            </button>
          )}
          {hasStudio && (
            <button
              type="button"
              className="btn"
              disabled={busy !== null}
              onClick={() => install(selected, "studio")}
            >
              Install Studio customizations
            </button>
          )}
          <button type="button" className="btn-link list-selection-clear" onClick={() => setSelected([])}>
            Clear
          </button>
        </div>
      ) : (
        <div className="list-toolbar">
          <button
            type="button"
            className="btn btn-primary"
            disabled={busy !== null}
            onClick={() => setCreating(true)}
          >
            {busy === "create" ? "Creating…" : "New"}
          </button>
          {shown.length > 1 && <span className="context-hint">★ New chats use this database</span>}
        </div>
      )}

      {databases && shown.length === 0 ? (
        <p className="context-hint">No database yet. New chats in this project make one.</p>
      ) : (
        <table className="odoo-list">
          <thead>
            <tr>
              <th className="odoo-list-check">
                <input
                  type="checkbox"
                  aria-label="Select all databases"
                  checked={allSelected}
                  onChange={() => setSelected(allSelected ? [] : shown.map((d) => d.name))}
                />
              </th>
              <th className="odoo-list-check" aria-label="Default" />
              <th>Name</th>
              <th>Version</th>
              <th>Client modules</th>
              <th>Studio</th>
              <th>Last used</th>
              <th className="odoo-list-number">Chats</th>
            </tr>
          </thead>
          <tbody>
            {shown.map((d) => (
              <tr
                key={d.name}
                className={selected.includes(d.name) ? "selected" : undefined}
                onClick={() => setViewing(d.name)}
              >
                <td className="odoo-list-check" onClick={(e) => e.stopPropagation()}>
                  <input
                    type="checkbox"
                    aria-label={`Select ${d.label}`}
                    checked={selected.includes(d.name)}
                    onChange={() => toggle(d.name)}
                  />
                </td>
                <td className="odoo-list-check" onClick={(e) => e.stopPropagation()}>
                  <button
                    type="button"
                    className={"star" + (d.isDefault ? " on" : "")}
                    aria-label={
                      d.isDefault ? `${d.label} is the default database` : `Make ${d.label} the default`
                    }
                    title={d.isDefault ? "New chats use this database" : "Make default"}
                    disabled={d.isDefault || busy !== null}
                    onClick={() => run("default", () => actions.setDefaultDatabase(project, d.name))}
                  >
                    {d.isDefault ? "★" : "☆"}
                  </button>
                </td>
                <td>
                  <button type="button" className="odoo-list-name" onClick={() => setViewing(d.name)}>
                    {d.label}
                  </button>
                </td>
                <td>
                  {d.version} {d.enterprise ? "Enterprise" : "Community"}
                </td>
                <td>
                  <ClientModulesCell database={d} />
                </td>
                <td>
                  {d.studioState ? (
                    <span className={`state state-${stateTone(d.studioState)}`}>
                      {stateLabel(d.studioState)}
                    </span>
                  ) : (
                    <span className="context-hint">—</span>
                  )}
                </td>
                <td className="context-hint">
                  {d.lastUsed ? new Date(d.lastUsed).toLocaleDateString() : "—"}
                </td>
                <td className="odoo-list-number">{d.chats}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}

      {busy === "install" && (
        <p role="status" className="context-hint">
          Installing… this can take a few minutes.
        </p>
      )}
      {error && (
        <div role="alert" className="dialog-error">
          {error}
        </div>
      )}
      {creating && (
        <NewDatabaseDialog
          defaultVersion={suggested}
          versions={versions}
          formFor={actions.databaseForm}
          include={{ clientModules, hasStudio, project }}
          onCancel={() => setCreating(false)}
          onCreate={(db, included) => {
            setCreating(false);
            void create(db, included);
          }}
        />
      )}
    </div>
  );
}

function ClientModulesCell({ database }: { database: ProjectDatabase }) {
  const summary = database.clientModules ? summarize(database.moduleStates) : null;
  if (!summary) return <span className="context-hint">—</span>;
  return <span className={`state state-${summary.tone}`}>{summary.text}</span>;
}
