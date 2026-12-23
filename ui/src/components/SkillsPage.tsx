import { useCallback, useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import type { Skill } from "../lib/bindings/Skill";
import type { SkillDraft } from "../lib/bindings/SkillDraft";
import type { SkillInfo } from "../lib/bindings/SkillInfo";
import { usedText } from "../lib/odooApps";
import ConfirmDialog from "./ConfirmDialog";
import FacetSearch, { matchesFacets, type Facet } from "./FacetSearch";
import { Icon } from "./Icon";
import Markdown from "./Markdown";
import Modal from "./Modal";
import { DialogHead } from "./Sheet";
import RowMenu from "./RowMenu";

export interface SkillActions {
  list: () => Promise<SkillInfo[]>;
  read: (id: string) => Promise<Skill>;
  save: (id: string | null, draft: SkillDraft) => Promise<SkillInfo>;
  remove: (id: string) => Promise<void>;
  duplicate: (id: string) => Promise<SkillInfo>;
  exportTo: (id: string, dest: string) => Promise<void>;
  writeWithAi: (request: string) => Promise<SkillDraft>;
  /** Ask where to save an export; null when cancelled. */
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
 * Skills: the built-in ones (read, duplicate, export) and the person's own (write,
 * write with AI, export, delete). Every skill is used in the chat with `/id`.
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
  const [toast, setToast] = useState<string | null>(null);
  const container = useRef<HTMLElement>(null);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), 2000);
    return () => clearTimeout(t);
  }, [toast]);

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
    setToast(`Duplicated as ${made.name}`);
  }
  async function exportSkill(skill: SkillInfo) {
    const dest = await actions.pickSavePath(`${skill.id}.md`);
    if (!dest) return;
    const done = await run("export", async () => {
      await actions.exportTo(skill.id, dest);
      return true;
    });
    if (done) setToast(`Exported ${skill.name}`);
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
        toast={toast}
        onChange={(draft) => setEditing({ ...editing, draft })}
        onBack={() => {
          setEditing(null);
          setError(null);
        }}
        onSave={async () => {
          const saved = await run("save", () => actions.save(editing.id, editing.draft));
          if (!saved) return;
          await reload();
          setEditing({ ...editing, id: saved.id, saved: editing.draft });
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
      </header>

      {error && (
        <div role="alert" className="banner-error">
          {error}
          <button className="icon-btn" aria-label="Dismiss" onClick={() => setError(null)}>
            ×
          </button>
        </div>
      )}
      <div className="database-controls">
        <button type="button" className="btn btn-primary" disabled={busy !== null} onClick={() => startNew()}>
          New skill
        </button>
        <button type="button" className="btn" disabled={busy !== null} onClick={() => setWriting(true)}>
          <Icon name="wand" size={14} /> Write with AI
        </button>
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
                      { text: "Export", icon: "download", run: () => void exportSkill(s) },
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
          }}
        />
      )}
      {deleting && (
        <ConfirmDelete list={deleting} onCancel={() => setDeleting(null)} onConfirm={confirmDelete} />
      )}
      <Toast text={toast} />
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

/** A short message at the bottom of the window that goes away after two seconds. */
function Toast({ text }: { text: string | null }) {
  return (
    <div className="toast-region" role="status" aria-live="polite">
      {text && <div className="toast">{text}</div>}
    </div>
  );
}

const SEND_ICON = (
  <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
    <path
      d="M12 19V5M5 12l7-7 7 7"
      fill="none"
      stroke="currentColor"
      strokeWidth="2.4"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

/** A small chat with Claude Code: describe the skill, get back a draft to change and save. */
function WriteWithAi({
  write,
  onCancel,
  onWritten,
}: {
  write: (request: string) => Promise<SkillDraft>;
  onCancel: () => void;
  onWritten: (draft: SkillDraft) => void;
}) {
  const [draft, setDraft] = useState("");
  const [asked, setAsked] = useState<string[]>([]);
  const [working, setWorking] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function send(e?: FormEvent) {
    e?.preventDefault();
    const text = draft.trim();
    if (!text || working) return;
    // Every message so far describes the same skill: send them together.
    const request = [...asked, text].join("\n\n");
    setAsked((a) => [...a, text]);
    setDraft("");
    setWorking(true);
    setError(null);
    try {
      onWritten(await write(request));
    } catch (err) {
      setError(String(err));
    } finally {
      setWorking(false);
    }
  }

  return (
    <Modal label="Write a skill with AI" onClose={onCancel}>
      <div className="dialog skill-ai">
        <DialogHead title="Write a skill with AI" onClose={onCancel} />
        <div className="skill-ai-messages">
          <div className="msg msg-assistant">
            Tell me what the skill is for: the kind of work, the steps, and the rules to keep. I write a draft
            you can change before saving.
          </div>
          {asked.map((text, i) => (
            <div key={i} className="msg msg-user">
              {text}
            </div>
          ))}
          {working && (
            <div role="status" className="chat-thinking">
              <span className="spinner" aria-hidden="true" /> Writing the skill…
            </div>
          )}
          {error && (
            <div role="alert" className="msg msg-error">
              {error}
            </div>
          )}
        </div>
        <form className="composer skill-ai-composer" onSubmit={send}>
          <textarea
            autoFocus
            aria-label="What should the skill do?"
            title="Enter to send · Shift+Enter for a new line"
            placeholder="e.g. Check that customer returns go back to the warehouse they were shipped from"
            rows={2}
            value={draft}
            disabled={working}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) void send(e);
            }}
          />
          <div className="composer-bar">
            <span className="context-hint">Claude Code</span>
            <button
              type="submit"
              className="send-btn"
              aria-label="Write skill"
              title="Write skill"
              disabled={working || !draft.trim()}
            >
              {SEND_ICON}
            </button>
          </div>
        </form>
      </div>
    </Modal>
  );
}

function SkillForm({
  editing,
  busy,
  error,
  toast,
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
  toast: string | null;
  onChange: (draft: SkillDraft) => void;
  onBack: () => void;
  onSave: () => void;
  onDuplicate: () => void;
  onExport: () => void;
  onDelete: () => void;
  confirm: ReactNode;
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
        {/* Like an Odoo form: actions next to the title, save and discard only with changes. */}
        <div className="skill-form-actions">
          {editing.id && (
            <RowMenu
              label={title}
              disabled={busy !== null}
              items={[
                { text: "Export", icon: "download", run: onExport },
                { text: "Duplicate", icon: "copy", run: onDuplicate },
                ...(builtIn ? [] : [{ text: "Delete", icon: "trash" as const, danger: true, run: onDelete }]),
              ]}
            />
          )}
          {!builtIn && (changed || !editing.id) && (
            <>
              <button
                type="button"
                className="icon-btn form-save"
                aria-label="Save"
                title="Save"
                disabled={busy !== null || !changed}
                aria-busy={busy === "save" || undefined}
                onClick={onSave}
              >
                <Icon name="cloudUpload" size={18} />
              </button>
              <button
                type="button"
                className="icon-btn"
                aria-label="Discard changes"
                title="Discard changes"
                onClick={onBack}
              >
                <Icon name="close" size={18} />
              </button>
            </>
          )}
        </div>
      </header>

      {builtIn && (
        <p className="skill-readonly-note">
          <Icon name="eye" size={14} /> Built-in skills come with the app and cannot be changed. Duplicate one
          from ⋯ to make your own version.
        </p>
      )}
      {error && (
        <div role="alert" className="banner-error">
          {error}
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
      <Toast text={toast} />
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
