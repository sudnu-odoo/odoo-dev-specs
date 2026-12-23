import { useCallback, useEffect, useRef, useState } from "react";
import { usePopover } from "../app/usePopover";
import type { Skill } from "../lib/bindings/Skill";
import type { SkillDraft } from "../lib/bindings/SkillDraft";
import type { SkillInfo } from "../lib/bindings/SkillInfo";
import { usedText } from "../lib/odooApps";
import ConfirmDialog from "./ConfirmDialog";
import FacetSearch, { matchesFacets, type Facet } from "./FacetSearch";
import { Icon } from "./Icon";
import Markdown from "./Markdown";
import { Dialog } from "./NewDatabaseDialog";
import RowMenu from "./RowMenu";

export interface SkillActions {
  list: () => Promise<SkillInfo[]>;
  read: (id: string) => Promise<Skill>;
  save: (id: string | null, draft: SkillDraft) => Promise<SkillInfo>;
  remove: (id: string) => Promise<void>;
  duplicate: (id: string) => Promise<SkillInfo>;
  importFrom: (path: string) => Promise<SkillInfo>;
  exportTo: (id: string, dest: string) => Promise<void>;
  writeWithAi: (request: string) => Promise<SkillDraft>;
  /** Ask for a `.md` file, a skill folder, or where to save; null when cancelled. */
  pickFile: () => Promise<string | null>;
  pickFolder: () => Promise<string | null>;
  pickSavePath: (suggestedName: string) => Promise<string | null>;
}

const PAGE_SIZE = 20;
const SEARCH_FIELDS = [
  { key: "name", label: "Name" },
  { key: "description", label: "Description" },
  { key: "source", label: "Source" },
];
const EMPTY: SkillDraft = { name: "", description: "", body: "" };

/** What the form shows: a skill being read or edited, or a new one (`id` null). */
interface Editing {
  id: string | null;
  builtIn: boolean;
  draft: SkillDraft;
  /** The saved text, to tell whether there are changes. */
  saved: SkillDraft;
}

/**
 * Skills: the built-in ones (read and duplicate) and the person's own (write,
 * write with AI, import, export, delete). Every skill is used in the chat with `/id`.
 */
export default function SkillsPage({ actions }: { actions: SkillActions }) {
  const [skills, setSkills] = useState<SkillInfo[] | null>(null);
  const [editing, setEditing] = useState<Editing | null>(null);
  const [facets, setFacets] = useState<Facet[]>([]);
  const [page, setPage] = useState(0);
  const [selected, setSelected] = useState<string[]>([]);
  const [deleting, setDeleting] = useState<SkillInfo[] | null>(null);
  const [writing, setWriting] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const container = useRef<HTMLElement>(null);

  const reload = useCallback(async () => {
    try {
      setSkills(await actions.list());
    } catch (e) {
      setError(String(e));
      setSkills([]);
    }
  }, [actions]);
  useEffect(() => {
    void reload();
  }, [reload]);

  async function run<T>(label: string, work: () => Promise<T>): Promise<T | undefined> {
    setBusy(label);
    setError(null);
    setNotice(null);
    try {
      return await work();
    } catch (e) {
      setError(String(e));
      return undefined;
    } finally {
      setBusy(null);
    }
  }

  async function open(id: string) {
    const skill = await run("open", () => actions.read(id));
    if (!skill) return;
    const draft = { name: skill.info.name, description: skill.info.description, body: skill.body };
    setEditing({ id, builtIn: skill.info.builtIn, draft, saved: draft });
  }
  const startNew = (draft: SkillDraft = EMPTY) =>
    setEditing({ id: null, builtIn: false, draft, saved: EMPTY });

  async function duplicate(id: string) {
    const made = await run("duplicate", () => actions.duplicate(id));
    if (!made) return;
    await reload();
    await open(made.id);
    setNotice(`Duplicated as ${made.name}. Change it as you like.`);
  }
  async function importSkill(kind: "file" | "folder") {
    const path = kind === "file" ? await actions.pickFile() : await actions.pickFolder();
    if (!path) return;
    const made = await run("import", () => actions.importFrom(path));
    if (!made) return;
    await reload();
    setNotice(`Imported ${made.name}. Use it in the chat with /${made.id}.`);
  }
  async function exportSkill(skill: SkillInfo) {
    const dest = await actions.pickSavePath(`${skill.id}.md`);
    if (!dest) return;
    if ((await run("export", () => actions.exportTo(skill.id, dest))) !== undefined)
      setNotice(`Saved ${skill.name} to share.`);
  }
  async function confirmDelete(list: SkillInfo[]) {
    setDeleting(null);
    await run("delete", async () => {
      for (const s of list) await actions.remove(s.id);
    });
    setSelected((s) => s.filter((id) => !list.some((x) => x.id === id)));
    if (editing && list.some((s) => s.id === editing.id)) setEditing(null);
    await reload();
  }

  const fieldText = (s: SkillInfo, field: string) =>
    field === "name"
      ? `${s.name} ${s.id}`
      : field === "description"
        ? s.description
        : s.builtIn
          ? "Built-in"
          : "Mine";
  const all = skills ?? [];
  const filtered = all.filter((s) => matchesFacets(facets, (f) => fieldText(s, f)));
  const currentPage = Math.min(page, Math.max(0, Math.ceil(filtered.length / PAGE_SIZE) - 1));
  const start = currentPage * PAGE_SIZE;
  const shown = filtered.slice(start, start + PAGE_SIZE);
  const own = shown.filter((s) => !s.builtIn);
  const chosen = all.filter((s) => selected.includes(s.id));
  const allOwnChosen = own.length > 0 && own.every((s) => selected.includes(s.id));

  if (editing)
    return (
      <SkillForm
        editing={editing}
        busy={busy}
        error={error}
        notice={notice}
        onChange={(draft) => setEditing({ ...editing, draft })}
        onBack={() => {
          setEditing(null);
          setError(null);
          setNotice(null);
        }}
        onSave={async () => {
          const saved = await run("save", () => actions.save(editing.id, editing.draft));
          if (!saved) return;
          await reload();
          setEditing({ ...editing, id: saved.id, saved: editing.draft });
          setNotice(`Saved. Use it in the chat with /${saved.id}.`);
        }}
        onDuplicate={() => editing.id && void duplicate(editing.id)}
        onExport={() => {
          const info = all.find((s) => s.id === editing.id);
          if (info) void exportSkill(info);
        }}
        onDelete={() => {
          const info = all.find((s) => s.id === editing.id);
          if (info) setDeleting([info]);
        }}
        confirm={
          deleting && (
            <ConfirmDelete list={deleting} onCancel={() => setDeleting(null)} onConfirm={confirmDelete} />
          )
        }
      />
    );

  return (
    <section ref={container} className="databases skills" aria-labelledby="skills-title">
      <header className="databases-header">
        <div>
          <h2 id="skills-title">Skills</h2>
          <p className="settings-lead">
            Instructions the AI follows for one kind of work. It picks a skill when its description fits, or
            use one in the chat with /.
          </p>
        </div>
        <div className="skills-header-actions">
          <ImportMenu onPick={(kind) => void importSkill(kind)} disabled={busy !== null} />
          <button type="button" className="btn" disabled={busy !== null} onClick={() => setWriting(true)}>
            <Icon name="wand" size={14} /> Write with AI
          </button>
          <button
            type="button"
            className="btn btn-primary"
            disabled={busy !== null}
            onClick={() => startNew()}
          >
            New skill
          </button>
        </div>
      </header>

      {error && (
        <div role="alert" className="banner-error">
          {error}
          <button className="icon-btn" aria-label="Dismiss" onClick={() => setError(null)}>
            ×
          </button>
        </div>
      )}
      {notice && (
        <div role="status" className="databases-progress">
          {notice}
        </div>
      )}

      <div className="database-controls">
        <FacetSearch
          label="Search skills"
          fields={SEARCH_FIELDS}
          facets={facets}
          onChange={(next) => {
            setFacets(next);
            setPage(0);
          }}
        />
        {filtered.length > 0 && (
          <nav className="database-pager" aria-label="Skill pages">
            <span>
              {start + 1}–{Math.min(start + PAGE_SIZE, filtered.length)} / {filtered.length}
            </span>
            <button
              type="button"
              className="pager-btn"
              aria-label="Previous"
              disabled={currentPage === 0}
              onClick={() => setPage(currentPage - 1)}
            >
              <Icon name="chevron" size={16} />
            </button>
            <button
              type="button"
              className="pager-btn"
              aria-label="Next"
              disabled={start + PAGE_SIZE >= filtered.length}
              onClick={() => setPage(currentPage + 1)}
            >
              <Icon name="chevron" size={16} />
            </button>
          </nav>
        )}
      </div>

      <div className="list-control">
        {chosen.length > 0 ? (
          <div className="list-selection" role="toolbar" aria-label="Selected skills">
            <button
              type="button"
              className="list-selection-count"
              aria-label="Clear selection"
              onClick={() => setSelected([])}
            >
              {chosen.length} selected <span aria-hidden="true">✕</span>
            </button>
            <button type="button" className="btn btn-danger" onClick={() => setDeleting(chosen)}>
              <Icon name="trash" size={14} /> Delete
            </button>
          </div>
        ) : (
          <span className="list-count" aria-live="polite">
            {skills === null
              ? ""
              : facets.length
                ? `${filtered.length} matching`
                : `${all.length} skills, ${all.filter((s) => !s.builtIn).length} of your own`}
          </span>
        )}
      </div>

      {skills === null ? (
        <div className="sheet-loading" role="status">
          <span className="spinner" aria-hidden="true" /> Loading skills…
        </div>
      ) : filtered.length === 0 ? (
        <div className="sheet-empty-state">
          <p>No matching skills.</p>
          <button type="button" className="btn btn-quiet btn-small" onClick={() => setFacets([])}>
            Clear filters
          </button>
        </div>
      ) : (
        <table className="odoo-list skills-list">
          <thead>
            <tr>
              <th className="odoo-list-check">
                <input
                  type="checkbox"
                  aria-label="Select all your skills"
                  checked={allOwnChosen}
                  disabled={own.length === 0}
                  onChange={() =>
                    setSelected(allOwnChosen ? [] : [...new Set([...selected, ...own.map((s) => s.id)])])
                  }
                />
              </th>
              <th>Name</th>
              <th>Description</th>
              <th>Source</th>
              <th>Changed</th>
              <th className="odoo-list-actions" aria-label="Actions" />
            </tr>
          </thead>
          <tbody>
            {shown.map((s) => (
              <tr
                key={s.id}
                aria-label={s.name}
                className={selected.includes(s.id) ? "selected" : undefined}
                onClick={() => void open(s.id)}
              >
                <td className="odoo-list-check" onClick={(e) => e.stopPropagation()}>
                  <input
                    type="checkbox"
                    aria-label={`Select ${s.name}`}
                    title={s.builtIn ? "Built-in skills cannot be deleted" : undefined}
                    disabled={s.builtIn}
                    checked={selected.includes(s.id)}
                    onChange={() =>
                      setSelected((list) =>
                        list.includes(s.id) ? list.filter((x) => x !== s.id) : [...list, s.id],
                      )
                    }
                  />
                </td>
                <td>
                  <span className="odoo-list-name-cell">
                    <button type="button" className="odoo-list-name" onClick={() => void open(s.id)}>
                      {s.name}
                    </button>
                    <small className="database-id">/{s.id}</small>
                  </span>
                </td>
                <td className="skills-description" title={s.description}>
                  {s.description || <span className="context-hint">—</span>}
                </td>
                <td>
                  <span className={s.builtIn ? "tag" : "tag tag-mine"}>
                    {s.builtIn ? "Built-in" : "Mine"}
                  </span>
                </td>
                <td className="context-hint">
                  {s.builtIn ? "—" : usedText(s.updatedAt).replace("used ", "")}
                </td>
                <td className="odoo-list-actions" onClick={(e) => e.stopPropagation()}>
                  <RowMenu
                    label={s.name}
                    disabled={busy !== null}
                    items={[
                      {
                        text: s.builtIn ? "View" : "Edit",
                        icon: s.builtIn ? "eye" : "pencil",
                        run: () => void open(s.id),
                      },
                      { text: "Duplicate", icon: "copy", run: () => void duplicate(s.id) },
                      { text: "Export", icon: "external", run: () => void exportSkill(s) },
                      ...(s.builtIn
                        ? []
                        : [
                            {
                              text: "Delete",
                              icon: "trash" as const,
                              danger: true,
                              run: () => setDeleting([s]),
                            },
                          ]),
                    ]}
                  />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}

      {writing && (
        <WriteWithAi
          onCancel={() => setWriting(false)}
          write={actions.writeWithAi}
          onWritten={(draft) => {
            setWriting(false);
            startNew(draft);
            setNotice("The AI wrote this draft. Read it, change what you like, then save.");
          }}
        />
      )}
      {deleting && (
        <ConfirmDelete list={deleting} onCancel={() => setDeleting(null)} onConfirm={confirmDelete} />
      )}
    </section>
  );
}

function ConfirmDelete({
  list,
  onCancel,
  onConfirm,
}: {
  list: SkillInfo[];
  onCancel: () => void;
  onConfirm: (list: SkillInfo[]) => void;
}) {
  return (
    <ConfirmDialog
      title={list.length === 1 ? "Delete skill?" : "Delete skills?"}
      message={`${list.length === 1 ? list[0].name : `${list.length} skills`} will be deleted. Export ${
        list.length === 1 ? "it" : "them"
      } first to keep a copy.`}
      action="Delete"
      danger
      onCancel={onCancel}
      onConfirm={() => onConfirm(list)}
    />
  );
}

function ImportMenu({ onPick, disabled }: { onPick: (kind: "file" | "folder") => void; disabled: boolean }) {
  const { open, setOpen, root } = usePopover();
  return (
    <div className="row-menu import-menu" ref={root} data-open={open || undefined}>
      <button
        type="button"
        className="btn"
        aria-haspopup="menu"
        aria-expanded={open}
        disabled={disabled}
        onClick={() => setOpen((o) => !o)}
      >
        Import
      </button>
      {open && (
        <div className="menu" role="menu" aria-label="Import a skill">
          {(
            [
              ["file", "A skill file (.md)"],
              ["folder", "A skill folder (SKILL.md)"],
            ] as const
          ).map(([kind, text]) => (
            <button
              key={kind}
              type="button"
              role="menuitem"
              className="menu-item"
              onClick={() => {
                setOpen(false);
                onPick(kind);
              }}
            >
              {text}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function WriteWithAi({
  write,
  onCancel,
  onWritten,
}: {
  write: (request: string) => Promise<SkillDraft>;
  onCancel: () => void;
  onWritten: (draft: SkillDraft) => void;
}) {
  const [request, setRequest] = useState("");
  const [working, setWorking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  return (
    <Dialog title="Write a skill with AI" onClose={onCancel}>
      <form
        className="dialog-form"
        onSubmit={async (e) => {
          e.preventDefault();
          if (!request.trim() || working) return;
          setWorking(true);
          setError(null);
          try {
            onWritten(await write(request.trim()));
          } catch (err) {
            setError(String(err));
          } finally {
            setWorking(false);
          }
        }}
      >
        <label className="dialog-field">
          <span>What should the skill do?</span>
          <textarea
            autoFocus
            rows={5}
            value={request}
            disabled={working}
            placeholder="Check that customer returns go back to the warehouse they were shipped from…"
            onChange={(e) => setRequest(e.target.value)}
          />
        </label>
        <p className="context-hint">Claude Code writes a draft you can read and change before saving.</p>
        {working && (
          <p role="status" className="context-hint">
            <span className="spinner spinner-small" aria-hidden="true" /> Writing… this takes about 15
            seconds.
          </p>
        )}
        {error && (
          <div role="alert" className="dialog-error">
            {error}
          </div>
        )}
        <div className="dialog-actions">
          <button type="button" className="btn" onClick={onCancel}>
            Cancel
          </button>
          <button type="submit" className="btn btn-primary" disabled={!request.trim() || working}>
            Write skill
          </button>
        </div>
      </form>
    </Dialog>
  );
}

function SkillForm({
  editing,
  busy,
  error,
  notice,
  onChange,
  onBack,
  onSave,
  onDuplicate,
  onExport,
  onDelete,
  confirm,
}: {
  editing: Editing;
  busy: string | null;
  error: string | null;
  notice: string | null;
  onChange: (draft: SkillDraft) => void;
  onBack: () => void;
  onSave: () => void;
  onDuplicate: () => void;
  onExport: () => void;
  onDelete: () => void;
  confirm: React.ReactNode;
}) {
  const { draft, builtIn } = editing;
  const [tab, setTab] = useState<"write" | "preview">(builtIn ? "preview" : "write");
  const changed =
    draft.name !== editing.saved.name ||
    draft.description !== editing.saved.description ||
    draft.body !== editing.saved.body;
  const title = draft.name.trim() || "New skill";
  return (
    <section className="databases skills skill-form" aria-label={title}>
      <header className="databases-header">
        <nav className="sheet-crumbs skill-crumbs" aria-label="Breadcrumb">
          <button type="button" className="sheet-crumb-link" onClick={onBack}>
            Skills
          </button>
          <span aria-hidden="true">/</span>
          <span className="sheet-crumb-current">{title}</span>
        </nav>
        <div className="skills-header-actions">
          {builtIn ? (
            <button type="button" className="btn btn-primary" disabled={busy !== null} onClick={onDuplicate}>
              <Icon name="copy" size={14} /> Duplicate to my skills
            </button>
          ) : (
            <>
              {editing.id && (
                <RowMenu
                  label={title}
                  disabled={busy !== null}
                  items={[
                    { text: "Duplicate", icon: "copy", run: onDuplicate },
                    { text: "Export", icon: "external", run: onExport },
                    { text: "Delete", icon: "trash", danger: true, run: onDelete },
                  ]}
                />
              )}
              <button type="button" className="btn" onClick={onBack}>
                {changed ? "Discard" : "Close"}
              </button>
              <button
                type="button"
                className="btn btn-primary"
                disabled={busy !== null || !changed}
                onClick={onSave}
              >
                {busy === "save" ? "Saving…" : "Save"}
              </button>
            </>
          )}
        </div>
      </header>

      {builtIn && (
        <p className="skill-readonly-note">
          <Icon name="eye" size={14} /> Built-in skills come with the app and cannot be changed. Duplicate one
          to make your own version.
        </p>
      )}
      {error && (
        <div role="alert" className="banner-error">
          {error}
        </div>
      )}
      {notice && (
        <div role="status" className="databases-progress">
          {notice}
        </div>
      )}

      <div className="skill-fields">
        <label className="dialog-field">
          <span>Name</span>
          <input
            value={draft.name}
            readOnly={builtIn}
            placeholder="Stock valuation check"
            onChange={(e) => onChange({ ...draft, name: e.target.value })}
          />
        </label>
        <label className="dialog-field">
          <span>When to use it</span>
          <input
            value={draft.description}
            readOnly={builtIn}
            placeholder="Before changing how stock is valued: find what else it touches."
            onChange={(e) => onChange({ ...draft, description: e.target.value })}
          />
        </label>
        <p className="context-hint">
          In the chat: <code>/{editing.id ?? (slugOf(draft.name) || "name")}</code>
        </p>
      </div>

      <div className="form-tabs" role="tablist" aria-label="Instructions">
        {!builtIn && (
          <button
            type="button"
            role="tab"
            aria-selected={tab === "write"}
            className="form-tab"
            onClick={() => setTab("write")}
          >
            Write
          </button>
        )}
        <button
          type="button"
          role="tab"
          aria-selected={tab === "preview"}
          className="form-tab"
          onClick={() => setTab("preview")}
        >
          {builtIn ? "Instructions" : "Preview"}
        </button>
      </div>
      <div className="form-tab-panel skill-body" role="tabpanel">
        {tab === "write" && !builtIn ? (
          <textarea
            className="sheet-text skill-editor"
            aria-label="Instructions"
            value={draft.body}
            placeholder={"Steps and rules the AI follows, in Markdown.\n\n1. …"}
            onChange={(e) => onChange({ ...draft, body: e.target.value })}
          />
        ) : (
          <div className="skill-preview">
            <Markdown text={draft.body || "_Nothing written yet._"} />
          </div>
        )}
      </div>
      {confirm}
    </section>
  );
}

/** The token a name will get, as the app makes it. */
function slugOf(name: string) {
  return name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
}
