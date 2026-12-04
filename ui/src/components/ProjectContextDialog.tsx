import { useEffect, useState } from "react";
import Modal from "./Modal";
import type { ProjectContext } from "../lib/bindings/ProjectContext";
import type { ContextFile } from "../lib/bindings/ContextFile";
import type { ContextModule } from "../lib/bindings/ContextModule";

export interface ProjectContextActions {
  load: (project: string) => Promise<ProjectContext>;
  saveInstructions: (project: string, text: string) => Promise<void>;
  addFile: (project: string, path: string) => Promise<ContextFile>;
  removeFile: (project: string, name: string) => Promise<void>;
  importModules: (project: string, path: string) => Promise<ContextModule[]>;
  removeModule: (project: string, name: string) => Promise<void>;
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

function size(bytes: number): string {
  const n = Number(bytes);
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

/**
 * What every session of a project reads, like a Claude Desktop project: the
 * client's instructions, files, and their own customizations (a Studio export or
 * custom modules) so specs build on the client's real Odoo.
 */
export default function ProjectContextDialog({
  project,
  actions,
  onClose,
  embedded = false,
  onChanged,
}: ProjectContextDialogProps) {
  const [ctx, setCtx] = useState<ProjectContext | null>(null);
  const [text, setText] = useState("");
  const [saved, setSaved] = useState(true);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);

  const reload = async () => {
    const c = await actions.load(project);
    setCtx(c);
    return c;
  };

  useEffect(() => {
    actions
      .load(project)
      .then((c) => {
        setCtx(c);
        setText(c.instructions);
      })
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
      await reload();
      onChanged?.();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  }

  async function saveInstructions() {
    if (saved) return;
    await run("instructions", async () => {
      await actions.saveInstructions(project, text);
      setSaved(true);
    });
  }

  const imported = (mods: ContextModule[]) => {
    const removed = mods.reduce((n, m) => n + m.removedRecords, 0);
    setNote(
      `Imported ${mods.map((m) => m.name).join(", ")}.` +
        (removed ? ` ${removed} customer record${removed === 1 ? "" : "s"} left out.` : ""),
    );
  };

  const content = (
    <>
      <section className="context-section" aria-label="Instructions">
        <h3>Instructions</h3>
        <textarea
          className="dialog-input context-instructions"
          aria-label="Instructions"
          placeholder="What the assistant should know about this client: their business, how they work, words they use…"
          value={text}
          rows={5}
          onChange={(e) => {
            setText(e.target.value);
            setSaved(false);
          }}
          onBlur={saveInstructions}
        />
        <div className="context-row-end">
          <span className="context-hint">{saved ? "Saved" : "Not saved yet"}</span>
          <button type="button" className="btn" disabled={saved || busy !== null} onClick={saveInstructions}>
            Save
          </button>
        </div>
      </section>

      <section className="context-section" aria-label="Files">
        <h3>Files</h3>
        {ctx && ctx.files.length === 0 && <p className="context-hint">No files yet.</p>}
        <ul className="context-list">
          {ctx?.files.map((f) => (
            <li key={f.name}>
              <span className="context-name">{f.name}</span>
              <span className="context-hint">{size(f.bytes)}</span>
              <button
                type="button"
                className="icon-btn"
                aria-label={`Remove ${f.name}`}
                title="Remove"
                disabled={busy !== null}
                onClick={() => run("remove", () => actions.removeFile(project, f.name))}
              >
                ×
              </button>
            </li>
          ))}
        </ul>
        <button
          type="button"
          className="btn"
          disabled={busy !== null}
          onClick={async () => {
            const path = await actions.pickFile("Add a file to the project", FILE_KINDS);
            if (path) await run("file", async () => void (await actions.addFile(project, path)));
          }}
        >
          {busy === "file" ? "Adding…" : "Add file"}
        </button>
        <p className="context-hint">A PDF or spreadsheet is kept as its text, with personal data removed.</p>
      </section>

      <section className="context-section" aria-label="Customizations">
        <h3>Client's customizations</h3>
        {ctx && ctx.modules.length === 0 && (
          <p className="context-hint">
            None yet. Import the client's Studio export (Odoo Online) or their custom modules (Odoo.sh) so
            specs build on what they already have.
          </p>
        )}
        <ul className="context-list">
          {ctx?.modules.map((m) => (
            <li key={m.name}>
              <span className="context-name">{m.name}</span>
              <span className="context-badge">{m.source === "studio" ? "Studio" : "Module"}</span>
              {m.removedRecords > 0 && (
                <span className="context-hint">{m.removedRecords} customer records left out</span>
              )}
              <button
                type="button"
                className="icon-btn"
                aria-label={`Remove ${m.name}`}
                title="Remove"
                disabled={busy !== null}
                onClick={() => run("remove", () => actions.removeModule(project, m.name))}
              >
                ×
              </button>
            </li>
          ))}
        </ul>
        <div className="context-buttons">
          <button
            type="button"
            className="btn"
            disabled={busy !== null}
            onClick={async () => {
              const path = await actions.pickFile("Studio export", [
                { name: "Studio export", extensions: ["zip"] },
              ]);
              if (path)
                await run("modules", async () => imported(await actions.importModules(project, path)));
            }}
          >
            Import Studio export (.zip)
          </button>
          <button
            type="button"
            className="btn"
            disabled={busy !== null}
            onClick={async () => {
              const path = await actions.pickFolder("Folder of the client's modules");
              if (path)
                await run("modules", async () => imported(await actions.importModules(project, path)));
            }}
          >
            Add module folder
          </button>
        </div>
        {busy === "modules" && <p className="context-hint">Importing…</p>}
        {note && (
          <p role="status" className="context-hint">
            {note}
          </p>
        )}
      </section>

      {error && (
        <div role="alert" className="dialog-error">
          {error}
        </div>
      )}
    </>
  );
  if (embedded) return <div className="project-context-side">{content}</div>;
  return (
    <Modal label="Project context" onClose={onClose} width="620px">
      <div className="dialog project-context">
        <h2>Project context: {project}</h2>
        <p className="context-lead">Every session of this project reads this.</p>
        {content}
        <div className="dialog-actions">
          <button
            type="button"
            className="btn btn-primary"
            onClick={async () => {
              await saveInstructions();
              onClose();
            }}
          >
            Done
          </button>
        </div>
      </div>
    </Modal>
  );
}
