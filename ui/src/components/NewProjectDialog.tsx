import { useState, type FormEvent } from "react";
import Modal from "./Modal";
import { Icon } from "./Icon";

export interface NewProjectDialogProps {
  /** Names already used, refused before asking the app. */
  existing: string[];
  /** Rejects with a message for the person. */
  onCreate: (name: string) => Promise<void>;
  onCancel: () => void;
}

/** Name a new project: a group for a client's sessions. */
export default function NewProjectDialog({ existing, onCreate, onCancel }: NewProjectDialogProps) {
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  async function submit(e: FormEvent) {
    e.preventDefault();
    const typed = name.trim();
    if (!typed || saving) return;
    if (existing.some((n) => n.toLowerCase() === typed.toLowerCase())) {
      setError(`A project named "${typed}" already exists.`);
      return;
    }
    setSaving(true);
    try {
      await onCreate(typed);
    } catch (err) {
      setError(String(err));
      setSaving(false);
    }
  }

  return (
    <Modal label="New project" onClose={onCancel} width="480px">
      <form
        className="dialog project-create"
        onSubmit={submit}
        onKeyDown={(e) => e.key === "Escape" && onCancel()}
      >
        <div className="sheet-head">
          <h2>New project</h2>
          <button type="button" className="icon-btn sheet-close" aria-label="Close" onClick={onCancel}>
            <Icon name="close" size={18} />
          </button>
        </div>
        <p className="project-create-lead">Keep a client's sessions, files and instructions together.</p>
        <label className="project-create-field">
          <span>Project name</span>
          <input
            autoFocus
            className="dialog-input"
            aria-label="Project name"
            placeholder="e.g. Acme Corporation"
            aria-invalid={!!error}
            aria-describedby={error ? "project-name-error" : undefined}
            disabled={saving}
            value={name}
            onChange={(e) => {
              setName(e.target.value);
              setError(null);
            }}
          />
        </label>
        {error && (
          <div id="project-name-error" role="alert" className="dialog-error">
            {error}
          </div>
        )}
        <div className="dialog-actions">
          <button type="button" className="btn" onClick={onCancel}>
            Cancel
          </button>
          <button type="submit" className="btn btn-primary" disabled={saving || !name.trim()}>
            {saving ? "Creating…" : "Create project"}
          </button>
        </div>
      </form>
    </Modal>
  );
}
