import { useEffect, useState, type ReactNode } from "react";
import Modal from "./Modal";
import { Icon, type IconName } from "./Icon";
import type { ProjectContext } from "../lib/bindings/ProjectContext";
import type { ContextFile } from "../lib/bindings/ContextFile";
import type { ContextModule } from "../lib/bindings/ContextModule";
import type { ModuleFolder } from "../lib/bindings/ModuleFolder";

export interface ProjectContextActions {
  load: (project: string) => Promise<ProjectContext>;
  saveInstructions: (project: string, text: string) => Promise<void>;
  /** The assistant writes the memory; people can only forget a line. */
  forgetMemory: (project: string, line: string) => Promise<void>;
  addFile: (project: string, path: string) => Promise<ContextFile>;
  removeFile: (project: string, name: string) => Promise<void>;
  /** The client's Studio export; replaces the previous one. */
  importStudio: (project: string, path: string) => Promise<ContextModule[]>;
  /** Modules in a zip (Odoo Online), copied. */
  importModules: (project: string, path: string) => Promise<ContextModule[]>;
  removeModule: (project: string, name: string) => Promise<void>;
  /** A folder of the client's modules (Odoo.sh), linked where it is. */
  addModuleFolder: (project: string, path: string) => Promise<ModuleFolder>;
  removeModuleFolder: (project: string, path: string) => Promise<void>;
  leaveOutModule: (project: string, path: string, module: string) => Promise<void>;
  /** Install the project's modules into its databases. */
  installModules: (project: string) => Promise<void>;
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

/** Any file, like Claude Desktop. */
const FILE_KINDS: { name: string; extensions: string[] }[] = [];
const ZIP = [{ name: "Zip", extensions: ["zip"] }];

type Detail = "instructions" | "files" | "memory" | "studio" | "modules";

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

  /** After the modules change: install them into the project's databases. */
  async function changeModules(label: string, work: () => Promise<void>) {
    await run(label, async () => {
      await work();
      const now = await actions.load(project);
      if (now.databases.length === 0) return;
      setCtx(now);
      setBusy("install");
      await actions.installModules(project);
    });
  }

  function show(d: Detail) {
    setError(null);
    if (d === "instructions") setDraft(ctx?.instructions ?? "");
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
    const path = await actions.pickFile("Studio export", ZIP);
    if (path) await changeModules("studio", async () => imported(await actions.importStudio(project, path)));
  };
  const addFolder = async () => {
    const path = await actions.pickFolder("Folder of the client's modules");
    if (path) await changeModules("modules", async () => void (await actions.addModuleFolder(project, path)));
  };
  const uploadZip = async () => {
    const path = await actions.pickFile("Modules (.zip)", ZIP);
    if (path)
      await changeModules("modules", async () => imported(await actions.importModules(project, path)));
  };

  const studio = ctx?.modules.filter((m) => m.source === "studio") ?? [];
  const uploaded = ctx?.modules.filter((m) => m.source === "module") ?? [];
  const folders = ctx?.moduleFolders ?? [];
  const moduleCount = uploaded.length + folders.reduce((n, f) => n + f.modules.length, 0);
  const memory = ctx?.memory.split("\n").filter((l) => l.trim()) ?? [];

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
      className="icon-btn sheet-remove"
      aria-label={`Remove ${label}`}
      title="Remove"
      disabled={busy !== null}
      onClick={onClick}
    >
      ×
    </button>
  );

  /**
   * A window like Claude Desktop's: the title, the window's actions and × on one
   * line, the content, and a summary or buttons at the bottom.
   */
  const popup = ({
    title,
    tools,
    lead,
    body,
    foot,
  }: {
    title: string;
    tools?: ReactNode;
    lead?: string;
    body: ReactNode;
    foot?: ReactNode;
  }) => (
    <Modal label={title} onClose={() => setDetail(null)} width="790px">
      <div className="dialog sheet">
        <div className="sheet-head">
          <h2>{title}</h2>
          <div className="sheet-tools">
            {tools}
            <button
              type="button"
              className="icon-btn sheet-close"
              aria-label="Close"
              title="Close"
              onClick={() => setDetail(null)}
            >
              <Icon name="close" size={18} />
            </button>
          </div>
        </div>
        {lead && <p className="sheet-lead">{lead}</p>}
        <div className="sheet-body">{body}</div>
        {busy === "install" && (
          <p role="status" className="sheet-note">
            Installing into the project's databases…
          </p>
        )}
        {error && (
          <div role="alert" className="dialog-error">
            {error}
          </div>
        )}
        {foot && <div className="sheet-foot">{foot}</div>}
      </div>
    </Modal>
  );

  const tool = (label: string, onClick: () => void) => (
    <button type="button" className="sheet-tool" disabled={busy !== null} onClick={onClick}>
      {label}
    </button>
  );

  const item = (key: string, icon: IconName, name: ReactNode, meta: ReactNode, end: ReactNode) => (
    <li key={key} className="sheet-item">
      <Icon name={icon} size={18} />
      <span className="sheet-item-name">{name}</span>
      {meta && <span className="sheet-item-meta">{meta}</span>}
      {end}
    </li>
  );

  const details: Record<Detail, () => ReactNode> = {
    instructions: () =>
      popup({
        title: "Set project instructions",
        lead: "What every session of this project should know about the client: their business, how they work, the words they use.",
        body: (
          <textarea
            className="sheet-text"
            aria-label="Instructions"
            placeholder="Furniture retailer with two warehouses; they say offer for a quotation…"
            value={draft}
            autoFocus
            onChange={(e) => setDraft(e.target.value)}
          />
        ),
        foot: (
          <>
            <button type="button" className="btn btn-quiet" onClick={() => setDetail(null)}>
              Cancel
            </button>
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
              Save instructions
            </button>
          </>
        ),
      }),
    memory: () =>
      popup({
        title: "Memory",
        body: (
          <ul className="sheet-list" aria-label="Memory">
            {memory.length === 0 && (
              <li className="sheet-empty">
                Nothing yet. The assistant adds what it learns about the client.
              </li>
            )}
            {memory.map((line) => {
              const text = line.replace(/^[-*]\s*/, "");
              return item(
                line,
                "brain",
                text,
                null,
                <button
                  type="button"
                  className="icon-btn sheet-remove"
                  aria-label={`Forget ${text}`}
                  title="Forget"
                  disabled={busy !== null}
                  onClick={() => run("memory", () => actions.forgetMemory(project, line))}
                >
                  ×
                </button>,
              );
            })}
          </ul>
        ),
        foot: (
          <span className="sheet-summary">Written by the assistant · {plural(memory.length, "note")}</span>
        ),
      }),
    files: () =>
      popup({
        title: "Files",
        tools: tool("Add", addFile),
        body: (
          <ul className="sheet-list">
            {ctx?.files.length === 0 && <li className="sheet-empty">No files yet.</li>}
            {ctx?.files.map((f) =>
              item(
                f.name,
                "files",
                f.name,
                size(f.bytes),
                remove(f.name, () => run("files", () => actions.removeFile(project, f.name))),
              ),
            )}
          </ul>
        ),
        foot: <span className="sheet-summary">{plural(ctx?.files.length ?? 0, "file")}</span>,
      }),
    studio: () =>
      popup({
        title: "Studio",
        tools: tool(studio.length ? "Replace" : "Import", importStudio),
        body: (
          <ul className="sheet-list">
            {studio.length === 0 && <li className="sheet-empty">No Studio export yet.</li>}
            {studio.map((m) =>
              item(
                m.name,
                "wand",
                m.name,
                m.removedRecords > 0 ? `${plural(m.removedRecords, "record")} left out` : null,
                remove(m.name, () => run("studio", () => actions.removeModule(project, m.name))),
              ),
            )}
          </ul>
        ),
      }),
    modules: () =>
      popup({
        title: "Custom modules",
        tools: (
          <>
            {tool("Upload zip", uploadZip)}
            {tool("Add folder", addFolder)}
          </>
        ),
        body: (
          <div className="module-groups">
            {moduleCount === 0 && folders.length === 0 && <p className="sheet-empty">No modules yet.</p>}
            {folders.map((f) => (
              <section key={f.path} className="module-group" aria-label={f.path}>
                <div className="sheet-item module-group-head">
                  <Icon name="folder" size={18} />
                  <span className="sheet-item-name context-path" title={f.path}>
                    {f.path}
                  </span>
                  <span className="sheet-item-meta">{plural(f.modules.length, "module")}</span>
                  {remove(f.path, () => run("modules", () => actions.removeModuleFolder(project, f.path)))}
                </div>
                <ul className="sheet-list nested">
                  {f.modules.map((m) =>
                    item(
                      m,
                      "code",
                      m,
                      null,
                      remove(m, () => run("modules", () => actions.leaveOutModule(project, f.path, m))),
                    ),
                  )}
                </ul>
              </section>
            ))}
            {uploaded.length > 0 && (
              <section className="module-group" aria-label="Uploaded">
                <div className="sheet-item module-group-head">
                  <Icon name="files" size={18} />
                  <span className="sheet-item-name context-path">Uploaded</span>
                </div>
                <ul className="sheet-list nested">
                  {uploaded.map((m) =>
                    item(
                      m.name,
                      "code",
                      m.name,
                      null,
                      remove(m.name, () => run("modules", () => actions.removeModule(project, m.name))),
                    ),
                  )}
                </ul>
              </section>
            )}
          </div>
        ),
        foot: <span className="sheet-summary">{plural(moduleCount, "module")}</span>,
      }),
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
        {row("memory", "brain", "Memory", memory.length ? plural(memory.length, "note") : null, "View", () =>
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
          moduleCount ? plural(moduleCount, "module") : null,
          "Add",
          () => show("modules"),
        )}
      </ul>
      {busy === "install" && !detail && (
        <p role="status" className="context-hint">
          Installing into the project's databases…
        </p>
      )}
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
