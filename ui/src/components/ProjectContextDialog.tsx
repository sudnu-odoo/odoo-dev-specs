import { useEffect, useState, type ReactNode } from "react";
import Modal from "./Modal";
import { Icon, type IconName } from "./Icon";
import type { ProjectContext } from "../lib/bindings/ProjectContext";
import type { ContextFile } from "../lib/bindings/ContextFile";
import type { ContextModule } from "../lib/bindings/ContextModule";
import type { DatabaseInfo } from "../lib/bindings/DatabaseInfo";

export interface ProjectContextActions {
  load: (project: string) => Promise<ProjectContext>;
  saveInstructions: (project: string, text: string) => Promise<void>;
  saveMemory: (project: string, text: string) => Promise<void>;
  addFile: (project: string, path: string) => Promise<ContextFile>;
  removeFile: (project: string, name: string) => Promise<void>;
  /** The client's Studio export; replaces the previous one. */
  importStudio: (project: string, path: string) => Promise<ContextModule[]>;
  /** A folder of the client's custom modules, added to those there. */
  importModules: (project: string, path: string) => Promise<ContextModule[]>;
  removeModule: (project: string, name: string) => Promise<void>;
  listDatabases: () => Promise<DatabaseInfo[]>;
  setDatabase: (project: string, database: string | null) => Promise<void>;
  /** Start the database and open it in the browser. */
  openDatabase: (name: string) => Promise<void>;
  /** Ask for a file of these kinds; null when cancelled. */
  pickFile: (title: string, kinds: { name: string; extensions: string[] }[]) => Promise<string | null>;
  pickFolder: (title: string) => Promise<string | null>;
}

export interface ProjectContextDialogProps {
  project: string;
  actions: ProjectContextActions;
  onClose: () => void;
  /** Shown in a page (the project's right column) instead of a dialog. */
  embedded?: boolean;
  /** Called after a change, so the page can refresh its lists. */
  onChanged?: () => void;
}

const FILE_KINDS = [
  {
    name: "PDF, spreadsheets, pictures and text",
    extensions: [
      "pdf",
      "xlsx",
      "xls",
      "ods",
      "png",
      "jpg",
      "jpeg",
      "gif",
      "webp",
      "md",
      "txt",
      "csv",
      "json",
      "xml",
    ],
  },
];

type Detail = "instructions" | "files" | "memory" | "studio" | "modules" | "database";

function size(bytes: number): string {
  const n = Number(bytes);
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/**
 * What every session of a project reads, laid out like a Claude Desktop project:
 * one row per part, its details in a small window.
 */
export default function ProjectContextDialog({
  project,
  actions,
  onClose,
  embedded = false,
  onChanged,
}: ProjectContextDialogProps) {
  const [ctx, setCtx] = useState<ProjectContext | null>(null);
  const [detail, setDetail] = useState<Detail | null>(null);
  const [draft, setDraft] = useState("");
  const [databases, setDatabases] = useState<DatabaseInfo[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);

  useEffect(() => {
    setCtx(null);
    actions
      .load(project)
      .then(setCtx)
      .catch((e) => setError(String(e)));
    // Loaded once per project.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [project]);

  async function run(label: string, work: () => Promise<void>) {
    setBusy(label);
    setError(null);
    setNote(null);
    try {
      await work();
      setCtx(await actions.load(project));
      onChanged?.();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  }

  function show(d: Detail) {
    setError(null);
    if (d === "instructions") setDraft(ctx?.instructions ?? "");
    if (d === "memory") setDraft(ctx?.memory ?? "");
    if (d === "database")
      actions
        .listDatabases()
        .then(setDatabases)
        .catch((e) => setError(String(e)));
    setDetail(d);
  }

  const imported = (mods: ContextModule[]) => {
    const removed = mods.reduce((n, m) => n + m.removedRecords, 0);
    if (removed) setNote(`${plural(removed, "customer record")} left out.`);
  };

  const addFile = async () => {
    const path = await actions.pickFile("Add a file to the project", FILE_KINDS);
    if (path) await run("files", async () => void (await actions.addFile(project, path)));
  };
  const importStudio = async () => {
    const path = await actions.pickFile("Studio export", [{ name: "Studio export", extensions: ["zip"] }]);
    if (path) await run("studio", async () => imported(await actions.importStudio(project, path)));
  };
  const addModules = async () => {
    const path = await actions.pickFolder("Folder of the client's modules");
    if (path) await run("modules", async () => imported(await actions.importModules(project, path)));
  };
  const openDatabase = (name: string) => run("open", () => actions.openDatabase(name));

  const studio = ctx?.modules.filter((m) => m.source === "studio") ?? [];
  const modules = ctx?.modules.filter((m) => m.source === "module") ?? [];
  const memoryLines = ctx?.memory.split("\n").filter((l) => l.trim()).length ?? 0;

  const row = (
    d: Detail,
    icon: IconName,
    label: string,
    meta: string | null,
    action: string,
    onAction: () => void,
  ) => (
    <li className="context-row">
      <button type="button" className="context-row-main" onClick={() => show(d)}>
        <Icon name={icon} size={18} />
        <span className="context-row-label">{label}</span>
        {meta && <span className="context-row-meta">{meta}</span>}
      </button>
      <button
        type="button"
        className="context-row-action"
        aria-label={`${action} ${label.toLowerCase()}`}
        disabled={busy !== null || !ctx}
        onClick={onAction}
      >
        {busy === d ? "…" : action}
      </button>
    </li>
  );

  const remove = (label: string, onClick: () => void) => (
    <button
      type="button"
      className="icon-btn"
      aria-label={`Remove ${label}`}
      title="Remove"
      disabled={busy !== null}
      onClick={onClick}
    >
      <Icon name="trash" size={14} />
    </button>
  );

  const database = databases.find((d) => d.name === ctx?.database);
  const popup = (title: string, body: ReactNode, footer?: ReactNode) => (
    <Modal label={title} onClose={() => setDetail(null)} width="560px">
      <div className="dialog context-detail">
        <h2>{title}</h2>
        {body}
        {error && (
          <div role="alert" className="dialog-error">
            {error}
          </div>
        )}
        <div className="dialog-actions">
          {footer}
          <button type="button" className="btn" onClick={() => setDetail(null)}>
            Close
          </button>
        </div>
      </div>
    </Modal>
  );

  const details: Record<Detail, () => ReactNode> = {
    instructions: () =>
      popup(
        "Instructions",
        <textarea
          className="dialog-input context-instructions"
          aria-label="Instructions"
          placeholder="Their business, how they work, words they use…"
          value={draft}
          rows={10}
          autoFocus
          onChange={(e) => setDraft(e.target.value)}
        />,
        <button
          type="button"
          className="btn btn-primary"
          disabled={busy !== null || draft === ctx?.instructions}
          onClick={() =>
            run("instructions", async () => {
              await actions.saveInstructions(project, draft);
              setDetail(null);
            })
          }
        >
          Save
        </button>,
      ),
    memory: () =>
      popup(
        "Memory",
        <textarea
          className="dialog-input context-instructions"
          aria-label="Memory"
          placeholder="Nothing yet. The assistant adds what it learns about the client here."
          value={draft}
          rows={12}
          onChange={(e) => setDraft(e.target.value)}
        />,
        <button
          type="button"
          className="btn btn-primary"
          disabled={busy !== null || draft === ctx?.memory}
          onClick={() =>
            run("memory", async () => {
              await actions.saveMemory(project, draft);
              setDetail(null);
            })
          }
        >
          Save
        </button>,
      ),
    files: () =>
      popup(
        "Files",
        <ul className="context-list">
          {ctx?.files.length === 0 && <li className="context-hint">No files yet.</li>}
          {ctx?.files.map((f) => (
            <li key={f.name}>
              <span className="context-name">{f.name}</span>
              <span className="context-hint">{size(f.bytes)}</span>
              {remove(f.name, () => run("files", () => actions.removeFile(project, f.name)))}
            </li>
          ))}
        </ul>,
        <button type="button" className="btn" disabled={busy !== null} onClick={addFile}>
          Add file
        </button>,
      ),
    studio: () =>
      popup(
        "Studio",
        <ul className="context-list">
          {studio.length === 0 && <li className="context-hint">No Studio export yet.</li>}
          {studio.map((m) => (
            <li key={m.name}>
              <span className="context-name">{m.name}</span>
              {m.removedRecords > 0 && (
                <span className="context-hint">{plural(m.removedRecords, "record")} left out</span>
              )}
              {remove(m.name, () => run("studio", () => actions.removeModule(project, m.name)))}
            </li>
          ))}
        </ul>,
        <button type="button" className="btn" disabled={busy !== null} onClick={importStudio}>
          {studio.length ? "Replace" : "Import"}
        </button>,
      ),
    modules: () =>
      popup(
        "Custom modules",
        <ul className="context-list">
          {modules.length === 0 && <li className="context-hint">No modules yet.</li>}
          {modules.map((m) => (
            <li key={m.name}>
              <span className="context-module">
                <span className="context-name">{m.name}</span>
                {m.path && (
                  <span className="context-path" title={m.path}>
                    {m.path}
                  </span>
                )}
              </span>
              {remove(m.name, () => run("modules", () => actions.removeModule(project, m.name)))}
            </li>
          ))}
        </ul>,
        <button type="button" className="btn" disabled={busy !== null} onClick={addModules}>
          Add modules
        </button>,
      ),
    database: () =>
      popup(
        "Database",
        <select
          className="dialog-input"
          aria-label="Database"
          value={ctx?.database ?? ""}
          disabled={busy !== null}
          onChange={(e) => run("database", () => actions.setDatabase(project, e.target.value || null))}
        >
          <option value="">None</option>
          {databases
            .filter((d) => !d.auto || d.name === ctx?.database)
            .map((d) => (
              <option key={d.name} value={d.name}>
                {d.label} · {d.version}
              </option>
            ))}
        </select>,
        ctx?.database && (
          <button
            type="button"
            className="btn btn-primary"
            disabled={busy !== null}
            onClick={() => openDatabase(ctx.database!)}
          >
            {busy === "open" ? "Starting…" : "Open"}
          </button>
        ),
      ),
  };

  const content = (
    <>
      <ul className="context-rows" aria-label="Project context">
        {row("instructions", "note", "Instructions", null, ctx?.instructions ? "Edit" : "Add", () =>
          show("instructions"),
        )}
        {row(
          "files",
          "files",
          "Files",
          ctx?.files.length ? plural(ctx.files.length, "file") : null,
          "Add",
          addFile,
        )}
        {row("memory", "brain", "Memory", memoryLines ? plural(memoryLines, "note") : null, "View", () =>
          show("memory"),
        )}
        {row(
          "studio",
          "wand",
          "Studio",
          studio[0]?.name ?? null,
          studio.length ? "Replace" : "Import",
          importStudio,
        )}
        {row(
          "modules",
          "code",
          "Custom modules",
          modules.length ? plural(modules.length, "module") : null,
          "Add",
          addModules,
        )}
        {row(
          "database",
          "database",
          "Database",
          ctx?.database ? (database?.label ?? ctx.database) : null,
          ctx?.database ? "Open" : "Choose",
          () => (ctx?.database ? openDatabase(ctx.database) : show("database")),
        )}
      </ul>
      {note && (
        <p role="status" className="context-hint">
          {note}
        </p>
      )}
      {error && !detail && (
        <div role="alert" className="dialog-error">
          {error}
        </div>
      )}
      {detail && details[detail]()}
    </>
  );

  // The database's label is shown in its row.
  useEffect(() => {
    if (ctx?.database && !databases.length) actions.listDatabases().then(setDatabases, () => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ctx?.database]);

  if (embedded) return <div className="project-context-side">{content}</div>;
  return (
    <Modal label="Project context" onClose={onClose} width="460px">
      <div className="dialog project-context">
        <h2>{project}</h2>
        {content}
        <div className="dialog-actions">
          <button type="button" className="btn btn-primary" onClick={onClose}>
            Done
          </button>
        </div>
      </div>
    </Modal>
  );
}
