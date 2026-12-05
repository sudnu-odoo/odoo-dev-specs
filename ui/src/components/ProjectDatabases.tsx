import { useCallback, useEffect, useState } from "react";
import NewDatabaseDialog from "./NewDatabaseDialog";
import type { DatabaseForm, DatabaseInfo, NewDatabase } from "../lib/types";

export interface ProjectDatabaseActions {
  listDatabases: () => Promise<DatabaseInfo[]>;
  databaseForm: (version: string) => Promise<DatabaseForm>;
  createDatabase: (database: NewDatabase) => Promise<DatabaseInfo>;
  linkDatabase: (project: string, database: string) => Promise<void>;
  unlinkDatabase: (project: string, database: string) => Promise<void>;
  /** Start the database and open it in the browser. */
  openDatabase: (name: string) => Promise<void>;
  stopDatabase: (name: string) => Promise<void>;
  /** Install the project's modules into its databases. */
  installModules: (project: string) => Promise<void>;
}

export interface ProjectDatabasesProps {
  project: string;
  /** The project's databases, by name. */
  linked: string[];
  actions: ProjectDatabaseActions;
  defaultVersion: string;
  versions?: string[];
  /** After a database is linked or unlinked. */
  onChanged: () => void;
}

/** The project's databases: made for it or added, opened, stopped; each runs its modules. */
export default function ProjectDatabases({
  project,
  linked,
  actions,
  defaultVersion,
  versions,
  onChanged,
}: ProjectDatabasesProps) {
  const [all, setAll] = useState<DatabaseInfo[] | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);

  const reload = useCallback(() => {
    actions
      .listDatabases()
      .then(setAll)
      .catch((e) => setError(String(e)));
  }, [actions]);
  useEffect(reload, [reload]);

  async function run(label: string, work: () => Promise<void>) {
    setBusy(label);
    setError(null);
    try {
      await work();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
      reload();
    }
  }

  /** A database joins the project and gets its modules. */
  const link = (name: string) =>
    run(`link ${name}`, async () => {
      await actions.linkDatabase(project, name);
      onChanged();
      setBusy("install");
      await actions.installModules(project);
    });

  const mine = linked.map((name) => all?.find((d) => d.name === name) ?? null);
  const others = (all ?? []).filter((d) => !d.auto && !linked.includes(d.name));

  return (
    <div className="project-databases">
      <ul className="project-list" aria-label="Databases">
        {all && linked.length === 0 && <p className="context-hint">No database yet.</p>}
        {linked.map((name, i) => {
          const db = mine[i];
          return (
            <li key={name} className="project-row database-row">
              <span className={"db-dot" + (db?.running ? " running" : "")} aria-hidden="true" />
              <span className="context-name">{db?.label ?? name}</span>
              <span className="context-hint">
                {db ? `${db.version}${db.running ? " · running" : ""}` : "Not found"}
              </span>
              {db && (
                <button
                  type="button"
                  className="btn"
                  disabled={busy !== null}
                  onClick={() => run(`open ${name}`, () => actions.openDatabase(name))}
                >
                  {busy === `open ${name}` ? "Starting…" : "Open"}
                </button>
              )}
              {db?.running && (
                <button
                  type="button"
                  className="btn"
                  disabled={busy !== null}
                  onClick={() => run(`stop ${name}`, () => actions.stopDatabase(name))}
                >
                  Stop
                </button>
              )}
              <button
                type="button"
                className="btn btn-square"
                aria-label={`Remove ${db?.label ?? name} from the project`}
                title="Remove from the project (the database is kept)"
                disabled={busy !== null}
                onClick={() =>
                  run(`unlink ${name}`, async () => {
                    await actions.unlinkDatabase(project, name);
                    onChanged();
                  })
                }
              >
                ×
              </button>
            </li>
          );
        })}
      </ul>

      <div className="project-databases-add">
        <button type="button" className="btn" disabled={busy !== null} onClick={() => setCreating(true)}>
          {busy === "create" ? "Creating…" : "New database"}
        </button>
        {others.length > 0 && (
          <select
            className="dialog-input"
            aria-label="Add a database"
            value=""
            disabled={busy !== null}
            onChange={(e) => e.target.value && link(e.target.value)}
          >
            <option value="">Add a database…</option>
            {others.map((d) => (
              <option key={d.name} value={d.name}>
                {d.label} · {d.version}
              </option>
            ))}
          </select>
        )}
      </div>
      {busy === "install" && (
        <p role="status" className="context-hint">
          Installing the project's modules…
        </p>
      )}
      {error && (
        <div role="alert" className="dialog-error">
          {error}
        </div>
      )}
      {creating && (
        <NewDatabaseDialog
          defaultVersion={defaultVersion}
          versions={versions}
          formFor={actions.databaseForm}
          onCancel={() => setCreating(false)}
          onCreate={(db) => {
            setCreating(false);
            void run("create", async () => {
              const made = await actions.createDatabase(db);
              await actions.linkDatabase(project, made.name);
              onChanged();
              setBusy("install");
              await actions.installModules(project);
            });
          }}
        />
      )}
    </div>
  );
}
