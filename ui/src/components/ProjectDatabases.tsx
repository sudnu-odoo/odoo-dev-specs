import { useCallback, useEffect, useState, type ReactNode } from "react";
import NewDatabaseDialog, { type Included } from "./NewDatabaseDialog";
import ProjectDatabaseDetails from "./ProjectDatabaseDetails";
import RowMenu from "./RowMenu";
import ConfirmDialog from "./ConfirmDialog";
import { SheetContent, SheetEmpty } from "./Sheet";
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
  /** Start the database without opening it. */
  startDatabase: (name: string) => Promise<void>;
  stopDatabase: (name: string) => Promise<void>;
  deleteDatabase: (project: string, name: string) => Promise<void>;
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

  /** Run one action on several databases, one after another. */
  const each = (label: string, names: string[], action: (name: string) => Promise<void>) =>
    run(label, async () => {
      for (const name of names) await action(name);
    });
  const [deleting, setDeleting] = useState<string[] | null>(null);
  const remove = (names: string[]) => setDeleting(names);
  const confirmDelete = (names: string[]) => {
    setDeleting(null);
    setSelected((s) => s.filter((n) => !names.includes(n)));
    if (viewing && names.includes(viewing)) setViewing(null);
    void each("delete", names, (n) => actions.deleteDatabase(project, n));
  };
  const deletingWhat = (names: string[]) =>
    names.length === 1
      ? (shown.find((d) => d.name === names[0])?.label ?? names[0])
      : `${names.length} databases`;

  const heading = current ? (
    <nav className="sheet-crumbs" aria-label="Breadcrumb">
      <button type="button" className="sheet-crumb-link" onClick={() => setViewing(null)}>
        Databases
      </button>
      <span aria-hidden="true">/</span>
      <span className="sheet-crumb-current">{current.label}</span>
    </nav>
  ) : undefined;

  return (
    <SheetContent
      title="Databases"
      heading={heading}
      className="databases-sheet"
      bodyClassName={current ? "" : "list-body"}
      bar={
        !current && (
          <div className="list-control">
            {selected.length > 0 ? (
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
                  onClick={() => each("start", selected, actions.startDatabase)}
                >
                  <Icon name="play" size={14} /> Start
                </button>
                <button
                  type="button"
                  className="btn"
                  disabled={busy !== null}
                  onClick={() => each("stop", selected, actions.stopDatabase)}
                >
                  <Icon name="stop" size={14} /> Stop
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
                <button
                  type="button"
                  className="btn btn-danger"
                  disabled={busy !== null}
                  onClick={() => remove(selected)}
                >
                  <Icon name="trash" size={14} /> Delete
                </button>
              </div>
            ) : null}
          </div>
        )
      }
      onClose={onClose}
      tools={
        !current &&
        databases !== null && (
          <span className="list-count sheet-count">
            {shown.length} database{shown.length === 1 ? "" : "s"}
          </span>
        )
      }
      action={
        !current && (
          <button
            type="button"
            className="btn btn-primary"
            disabled={busy !== null}
            onClick={() => setCreating(true)}
          >
            {busy === "create" ? "Creating…" : "New database"}
          </button>
        )
      }
      foot={
        <>
          {busy === "install" && (
            <p role="status" className="sheet-note">
              Installing… this can take a few minutes.
            </p>
          )}
          {error && !current && (
            <div role="alert" className="dialog-error">
              {error}
            </div>
          )}
        </>
      }
    >
      {current ? (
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
      ) : (
        <>
          {databases === null ? (
            <div className="sheet-loading" role="status">
              <span className="spinner" aria-hidden="true" /> Loading databases…
            </div>
          ) : shown.length === 0 ? (
            <SheetEmpty
              title="No databases"
              hint="One is made when a session first needs Odoo, or click New database."
            />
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
                        disabled={busy !== null}
                        items={[
                          d.running
                            ? {
                                text: "Stop",
                                icon: "stop" as const,
                                run: () => void run("stop", () => actions.stopDatabase(d.name)),
                              }
                            : {
                                text: "Start",
                                icon: "play" as const,
                                run: () => void run("start", () => actions.startDatabase(d.name)),
                              },
                          {
                            text: "Open in browser",
                            icon: "external" as const,
                            run: () => void run("open", () => actions.openDatabase(d.name)),
                          },
                          ...(d.isDefault
                            ? []
                            : [
                                {
                                  text: "Set as default",
                                  icon: "pin" as const,
                                  run: () => void setDefault(d.name),
                                },
                              ]),
                          {
                            text: "Delete",
                            icon: "trash" as const,
                            danger: true,
                            run: () => remove([d.name]),
                          },
                        ]}
                      />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </>
      )}

      {deleting && (
        <ConfirmDialog
          title={deleting.length === 1 ? "Delete database?" : "Delete databases?"}
          message={`${deletingWhat(deleting)} and all its data will be deleted. This cannot be undone.`}
          action="Delete"
          danger
          onCancel={() => setDeleting(null)}
          onConfirm={() => confirmDelete(deleting)}
        />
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
    </SheetContent>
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
