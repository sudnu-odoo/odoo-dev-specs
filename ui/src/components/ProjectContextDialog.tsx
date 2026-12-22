import { Fragment, useEffect, useState, type ReactNode } from "react";
import Modal from "./Modal";
import Sheet, { SheetEmpty } from "./Sheet";
import ViewToggle, { useLayout } from "./ViewToggle";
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
  /** Open the file in the computer's default app. */
  launchFile?: (project: string, name: string) => Promise<void>;
  /** A thumbnail (data URL) for pictures and PDFs; null otherwise. */
  filePreview?: (project: string, name: string) => Promise<string | null>;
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
  /** Which rows to show, in order (default: all). */
  rows?: Detail[];
  /** Where installs go, for the waiting line: "the project's databases" or "this database". */
  installTarget?: string;
}

const FILE_KINDS: { name: string; extensions: string[] }[] = [];
const ZIP = [{ name: "Zip", extensions: ["zip"] }];

export type Detail = "instructions" | "files" | "memory" | "studio" | "modules";
const ALL_ROWS: Detail[] = ["instructions", "files", "memory", "studio", "modules"];

function size(bytes: number): string {
  const n = Number(bytes);
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

/** "PDF", "XLSX"…: what a file is, at a glance. */
const extension = (name: string) => (name.includes(".") ? name.split(".").pop()!.toUpperCase() : "FILE");

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

export default function ProjectContextDialog({
  project,
  actions,
  onClose,
  embedded = false,
  onChanged,
  rows = ALL_ROWS,
  installTarget = "the project's databases",
}: ProjectContextDialogProps) {
  const installing = `Installing into ${installTarget}…`;
  const [ctx, setCtx] = useState<ProjectContext | null>(null);
  const [detail, setDetail] = useState<Detail | null>(null);
  const [draft, setDraft] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [opening, setOpening] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [filesLayout, setFilesLayout] = useLayout("filesLayout");

  useEffect(() => {
    let current = true;
    setCtx(null);
    setError(null);
    actions
      .load(project)
      .then((context) => {
        if (current) setCtx(context);
      })
      .catch((e) => {
        if (current) setError(String(e));
      });
    return () => {
      current = false;
    };
  }, [project, actions]);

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

  async function changeModules(label: string, work: () => Promise<void>) {
    await run(label, async () => {
      await work();
      // The first database is made when the project has none.
      setCtx(await actions.load(project));
      setBusy("install");
      await actions.installModules(project);
    });
  }

  function show(d: Detail) {
    setError(null);
    if (d === "instructions") setDraft(ctx?.instructions ?? "");
    setDetail(d);
  }

  const addFile = async () => {
    const path = await actions.pickFile("Add a file to the project", FILE_KINDS);
    if (path) await run("files", async () => void (await actions.addFile(project, path)));
  };
  const importStudio = async () => {
    const path = await actions.pickFile("Studio export", ZIP);
    if (path) await changeModules("studio", async () => void (await actions.importStudio(project, path)));
  };
  const addFolder = async () => {
    const path = await actions.pickFolder("Folder of the client's modules");
    if (path) await changeModules("modules", async () => void (await actions.addModuleFolder(project, path)));
  };

  const studio = ctx?.modules.filter((m) => m.source === "studio") ?? [];
  const uploaded = ctx?.modules.filter((m) => m.source === "module") ?? [];
  const folders = ctx?.moduleFolders ?? [];
  const moduleCount = uploaded.length + folders.reduce((n, f) => n + f.modules.length, 0);
  const memory = ctx?.memory.split("\n").filter((l) => l.trim()) ?? [];

  const row = (d: Detail, icon: IconName, label: string, meta: string | null) => (
    <li className="context-row">
      <button
        type="button"
        className="context-row-main"
        aria-label={`View ${label.toLowerCase()}`}
        disabled={busy !== null || !ctx}
        onClick={() => show(d)}
      >
        <Icon name={icon} size={18} />
        <span className="context-row-label">{label}</span>
        {meta && <span className="context-row-meta">{meta}</span>}
        <span className="context-row-chevron">
          <Icon name="chevron" size={16} />
        </span>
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

  const popup = ({
    title,
    lead,
    tools,
    action,
    body,
    total,
    foot,
    size = "fit",
  }: {
    total?: ReactNode;
    size?: "list" | "fit";
    title: string;
    lead?: string;
    tools?: ReactNode;
    /** The primary action, at the top right. */
    action?: ReactNode;
    body: ReactNode;
    foot?: ReactNode;
  }) => (
    <Sheet
      title={title}
      size={size}
      lead={lead}
      tools={tools}
      action={action}
      onClose={() => setDetail(null)}
      foot={
        <>
          {total}
          {busy === "install" && (
            <p role="status" className="sheet-note">
              {installing}
            </p>
          )}
          {error && (
            <div role="alert" className="dialog-error">
              {error}
            </div>
          )}
          {foot && <div className="sheet-foot">{foot}</div>}
        </>
      }
    >
      {body}
    </Sheet>
  );

  const tool = (label: string, onClick: () => void) => (
    <button type="button" className="btn btn-primary" disabled={busy !== null} onClick={onClick}>
      {label}
    </button>
  );

  const item = (
    key: string,
    icon: IconName,
    name: ReactNode,
    meta: ReactNode,
    end: ReactNode,
    onOpen?: () => void,
  ) => (
    <li key={key} className="sheet-item">
      <Icon name={icon} size={18} />
      {onOpen ? (
        <button
          type="button"
          className="sheet-item-name sheet-item-open"
          title={`Open ${key}`}
          aria-busy={opening === key || undefined}
          onClick={onOpen}
        >
          {name}
          {openingMark(key)}
        </button>
      ) : (
        <span className="sheet-item-name">{name}</span>
      )}
      {meta && <span className="sheet-item-meta">{meta}</span>}
      {end}
    </li>
  );
  const launch = (name: string) => {
    if (!actions.launchFile || opening) return;
    setError(null);
    setOpening(name);
    actions
      .launchFile(project, name)
      .catch((e) => setError(String(e)))
      // The other app takes a moment to show its window.
      .finally(() => setTimeout(() => setOpening(null), 600));
  };
  const openingMark = (name: string) =>
    opening === name && (
      <span className="file-opening" role="status">
        <span className="spinner spinner-small" aria-hidden="true" /> Opening…
      </span>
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
              <li>
                <SheetEmpty title="No memory" hint="The assistant adds what it learns about the client." />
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
    files: () => {
      const files = ctx?.files ?? [];
      const total = files.reduce((n, f) => n + Number(f.bytes), 0);
      const removeFile = (f: ContextFile) =>
        remove(f.name, () => run("files", () => actions.removeFile(project, f.name)));
      return popup({
        title: "Files",
        size: "list",
        total:
          files.length > 0 ? (
            <div className="sheet-total" aria-label="Total size">
              <span>{plural(files.length, "file")}</span>
              <span>{size(total)}</span>
            </div>
          ) : undefined,
        tools: files.length > 0 && <ViewToggle layout={filesLayout} onChange={setFilesLayout} />,
        action: tool("Add files", addFile),
        body:
          files.length === 0 ? (
            <SheetEmpty
              title="No files"
              hint="Add reference files to share across this project's sessions."
            />
          ) : filesLayout === "list" ? (
            <ul className="sheet-list layout-swap-list" aria-label="Files">
              {files.map((f) =>
                item(f.name, "files", f.name, size(f.bytes), removeFile(f), () => launch(f.name)),
              )}
            </ul>
          ) : (
            <ul className="file-grid layout-swap-grid" aria-label="Files">
              {files.map((f) => (
                <li key={f.name} className="file-card">
                  <button
                    type="button"
                    className="file-card-open"
                    aria-busy={opening === f.name || undefined}
                    title={`Open ${f.name}`}
                    onClick={() => launch(f.name)}
                  >
                    <FilePreview project={project} name={f.name} load={actions.filePreview} />
                    <span className="file-card-name">{f.name}</span>
                    <span className="context-hint">{size(f.bytes)}</span>
                    {openingMark(f.name)}
                  </button>
                  {removeFile(f)}
                </li>
              ))}
            </ul>
          ),
      });
    },
    studio: () =>
      popup({
        title: "Studio",
        action: tool(studio.length ? "Replace export" : "Import Studio export", importStudio),
        body: (
          <>
            {studio.length === 0 && (
              <SheetEmpty
                title="No Studio export"
                hint="Import the client's Odoo Studio export for this project."
              />
            )}
            <ul className="sheet-list">
              {studio.map((m) =>
                item(
                  m.name,
                  "wand",
                  m.name,
                  null,
                  remove(m.name, () => run("studio", () => actions.removeModule(project, m.name))),
                ),
              )}
            </ul>
          </>
        ),
      }),
    modules: () =>
      popup({
        title: "Custom modules",
        action: tool("Add folder", addFolder),
        body: (
          <div className="module-groups">
            {moduleCount === 0 && folders.length === 0 && (
              <SheetEmpty
                title="No custom modules"
                hint="Add a local folder containing the client's Odoo modules."
              />
            )}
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
      }),
  };

  const rowFor: Record<Detail, () => ReactNode> = {
    instructions: () => row("instructions", "note", "Instructions", ctx?.instructions ? "Set" : null),
    files: () => row("files", "files", "Files", ctx?.files.length ? plural(ctx.files.length, "file") : null),
    memory: () => row("memory", "brain", "Memory", memory.length ? plural(memory.length, "note") : null),
    studio: () => row("studio", "wand", "Studio import", studio[0]?.name ?? null),
    modules: () =>
      row("modules", "code", "Custom modules", moduleCount ? plural(moduleCount, "module") : null),
  };

  const content = (
    <>
      <ul className="context-rows" aria-label="Project context">
        {rows.map((d) => (
          <Fragment key={d}>{rowFor[d]()}</Fragment>
        ))}
      </ul>
      {busy === "install" && !detail && (
        <p role="status" className="context-hint">
          {installing}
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

/** A file's first look: its picture or first page, else its kind. */
function FilePreview({
  project,
  name,
  load,
}: {
  project: string;
  name: string;
  load?: (project: string, name: string) => Promise<string | null>;
}) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let current = true;
    setSrc(null);
    load?.(project, name)
      .then((url) => current && setSrc(url))
      .catch(() => {});
    return () => {
      current = false;
    };
  }, [project, name, load]);
  return (
    <span className="file-card-kind" aria-hidden="true">
      {src ? <img src={src} alt="" /> : extension(name)}
    </span>
  );
}
