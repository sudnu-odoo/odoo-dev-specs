import { useCallback, useEffect, useState, type ReactNode } from "react";
import NewDatabaseDialog, { type Included } from "./NewDatabaseDialog";
import ProjectDatabaseDetails from "./ProjectDatabaseDetails";
import RowMenu from "./RowMenu";
import { Icon } from "./Icon";
import type { ProjectContextActions } from "./ProjectContextDialog";
import { stateLabel, stateTone, summarize } from "../lib/moduleStates";
import { usedText } from "../lib/odooApps";
import type { DatabaseForm, NewDatabase } from "../lib/types";
import type { Customization } from "../lib/bindings/Customization";
import type { NewProjectDatabase } from "../lib/bindings/NewProjectDatabase";
import type { ProjectDatabase } from "../lib/bindings/ProjectDatabase";
import type { VersionGuess } from "../lib/bindings/VersionGuess";

export interface ProjectDatabaseActions
  extends Pick<ProjectContextActions, "addModuleFolder" | "importStudio" | "pickFile" | "pickFolder"> {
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
  /** How many custom modules the project has, and whether it has a Studio import. */
  clientModules: number;
  hasStudio: boolean;
  defaultVersion: string;
  versions?: string[];
  /** After a database or the customizations changed. */
  onChanged: () => void;
  /** Where the custom modules and the Studio import are changed, shown in the details. */
  /** Where the project's custom modules or Studio import are changed, per tab. */
  customizations?: (row: "modules" | "studio") => ReactNode;
  onClose: () => void;
}

const ZIP = [{ name: "Zip", extensions: ["zip"] }];

/**
 * The project's databases as an Odoo list in a pop-up. Selecting some offers to
 * add custom modules or a Studio import to all of them; a row opens its form.
 */
export default function ProjectDatabases({
  project,
  actions,
  clientModules,
  hasStudio,
  defaultVersion,
  versions,
  onChanged,
  customizations,
  onClose,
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

  /** Add a module folder or a Studio import to the project and install it on the selected databases. */
  async function addTo(names: string[], customization: Customization) {
    const path =
      customization === "clientModules"
        ? await actions.pickFolder("Folder of the client's modules")
        : await actions.pickFile("Studio import", ZIP);
    if (!path) return;
    await run("install", async () => {
      if (customization === "clientModules") await actions.addModuleFolder(project, path);
      else await actions.importStudio(project, path);
      await actions.installCustomization(project, names, customization);
    });
  }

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
  const allSelected = shown.length > 0 && selected.length === shown.length;
  const toggle = (name: string) =>
    setSelected((s) => (s.includes(name) ? s.filter((n) => n !== name) : [...s, name]));

  const setDefault = (name: string) => run("default", () => actions.setDefaultDatabase(project, name));

  return (
    <div className="dialog sheet databases-sheet">
      <div className="sheet-head">
        {current ? (
          <nav className="sheet-crumbs" aria-label="Breadcrumb">
            <button type="button" className="sheet-crumb-link" onClick={() => setViewing(null)}>
              Databases
            </button>
            <span aria-hidden="true">/</span>
            <span className="sheet-crumb-current">{current.label}</span>
          </nav>
        ) : (
          <h2>Databases</h2>
        )}
        <div className="sheet-tools">
          <button
            type="button"
            className="icon-btn sheet-close"
            aria-label="Close"
            title="Close"
            onClick={onClose}
          >
            <Icon name="close" size={18} />
          </button>
        </div>
      </div>

      {current ? (
        <div className="sheet-body">
          <ProjectDatabaseDetails
            database={current}
            busy={busy}
            error={error}
            onOpen={() => run("open", () => actions.openDatabase(current.name))}
            onStop={() => run("stop", () => actions.stopDatabase(current.name))}
            onSetDefault={() => setDefault(current.name)}
            onInstall={(customization) => install([current.name], customization)}
            customizations={customizations}
          />
        </div>
      ) : (
        <>
          <div className="list-control">
            <button
              type="button"
              className="btn btn-primary"
              disabled={busy !== null}
              onClick={() => setCreating(true)}
            >
              {busy === "create" ? "Creating…" : "New database"}
            </button>
            {selected.length > 0 && (
              <div className="list-selection" role="toolbar" aria-label="Selected databases">
                <button
                  type="button"
                  className="list-selection-count"
                  aria-label="Clear selection"
                  onClick={() => setSelected([])}
                >
                  {selected.length} selected <span aria-hidden="true">✕</span>
                </button>
                <button
                  type="button"
                  className="btn"
                  disabled={busy !== null}
                  onClick={() => addTo(selected, "clientModules")}
                >
                  <Icon name="code" size={14} /> Add custom module
                </button>
                <button
                  type="button"
                  className="btn"
                  disabled={busy !== null}
                  onClick={() => addTo(selected, "studio")}
                >
                  <Icon name="wand" size={14} /> Add Studio import
                </button>
              </div>
            )}
            <span className="list-count">
              {shown.length} database{shown.length === 1 ? "" : "s"}
            </span>
          </div>

          <div className="sheet-body list-body">
            {databases && shown.length === 0 ? (
              <p className="project-empty">
                No database yet. One is made when a session first needs Odoo, or click New database.
              </p>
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
                    <th>Name</th>
                    <th>Version</th>
                    <th>Custom modules</th>
                    <th>Studio</th>
                    <th>Last used</th>
                    <th className="odoo-list-number">Sessions</th>
                    <th className="odoo-list-actions" aria-label="Actions" />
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
                      <td>
                        <span className="odoo-list-name-cell">
                          <button type="button" className="odoo-list-name" onClick={() => setViewing(d.name)}>
                            {d.label}
                          </button>
                          {d.isDefault && (
                            <span className="tag" title="New sessions in this project use it">
                              Default
                            </span>
                          )}
                        </span>
                      </td>
                      <td>
                        <span className="odoo-list-version">
                          <span
                            className="database-dot"
                            data-running={d.running ? "true" : undefined}
                            title={d.running ? "Running" : "Stopped"}
                          />
                          {d.version} {d.enterprise ? "Enterprise" : "Community"}
                        </span>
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
                      <td className="context-hint">{d.lastUsed ? usedText(d.lastUsed) : "—"}</td>
                      <td className="odoo-list-number">{d.chats}</td>
                      <td className="odoo-list-actions" onClick={(e) => e.stopPropagation()}>
                        <RowMenu
                          label={d.label}
                          items={[
                            ...(d.isDefault
                              ? []
                              : [
                                  {
                                    text: "Set as default",
                                    icon: "pin" as const,
                                    run: () => setDefault(d.name),
                                  },
                                ]),
                            {
                              text: "Open in browser",
                              icon: "external" as const,
                              run: () => void run("open", () => actions.openDatabase(d.name)),
                            },
                          ]}
                        />
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
          {busy === "install" && (
            <p role="status" className="sheet-note">
              Installing… this can take a few minutes.
            </p>
          )}
          {error && (
            <div role="alert" className="dialog-error">
              {error}
            </div>
          )}
        </>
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

/** Like Odoo's progress bar: how many of the custom modules are up to date. */
function ClientModulesCell({ database }: { database: ProjectDatabase }) {
  const summary = database.clientModules ? summarize(database.moduleStates) : null;
  if (!summary) return <span className="context-hint">—</span>;
  const inProject = database.moduleStates.filter((m) => m.state.kind !== "removedFromFolder");
  const done = inProject.filter((m) => m.state.kind === "upToDate").length;
  const share = inProject.length ? done / inProject.length : 0;
  return (
    <span className="module-progress">
      <span className={`module-progress-bar tone-${summary.tone}`} aria-hidden="true">
        <i style={{ width: `${Math.round(share * 100)}%` }} />
      </span>
      <span className={`state state-${summary.tone}`}>{summary.text}</span>
    </span>
  );
}
