import { useState } from "react";
import Modal from "./Modal";
import { DialogHead } from "./Sheet";

export interface EditProjectDialogProps {
  name: string;
  description: string;
  /** Only the name: the "Rename" menu entry. */
  nameOnly?: boolean;
  onSave: (name: string, description: string) => Promise<void>;
  onClose: () => void;
}

/** A project's name and what it is about. */
export default function EditProjectDialog({
  name,
  description,
  nameOnly = false,
  onSave,
  onClose,
}: EditProjectDialogProps) {
  const [draftName, setDraftName] = useState(name);
  const [draftDescription, setDraftDescription] = useState(description);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const title = nameOnly ? "Rename project" : "Edit details";
  const unchanged = draftName.trim() === name && draftDescription.trim() === description.trim();

  async function save() {
    setSaving(true);
    setError(null);
    try {
      await onSave(draftName.trim(), draftDescription.trim());
      onClose();
    } catch (e) {
      setError(String(e));
      setSaving(false);
    }
  }

  return (
    <Modal label={title} onClose={onClose} width="560px">
      <form
        className="dialog edit-project"
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <DialogHead title={title} onClose={onClose} />
        <label className="field">
          <span>Name</span>
          <input value={draftName} autoFocus onChange={(e) => setDraftName(e.target.value)} />
        </label>
        {!nameOnly && (
          <label className="field">
            <span>Description</span>
            <textarea
              rows={5}
              placeholder="Furniture retailer moving from SAP; two warehouses."
              value={draftDescription}
              onChange={(e) => setDraftDescription(e.target.value)}
            />
          </label>
        )}
        {error && (
          <div role="alert" className="dialog-error">
            {error}
          </div>
        )}
        <div className="dialog-actions">
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            type="submit"
            className="btn btn-primary"
            disabled={saving || !draftName.trim() || unchanged}
          >
            Save
          </button>
        </div>
      </form>
    </Modal>
  );
}
