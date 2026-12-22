import Modal from "./Modal";
import { DialogHead } from "./Sheet";

export interface ConfirmDialogProps {
  title: string;
  message: string;
  /** The button that does it, e.g. "Delete". */
  action: string;
  /** Shown in red: it cannot be undone. */
  danger?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

/** "Are you sure?" in the app's own style, before something that cannot be undone. */
export default function ConfirmDialog({
  title,
  message,
  action,
  danger = false,
  onConfirm,
  onCancel,
}: ConfirmDialogProps) {
  return (
    <Modal label={title} onClose={onCancel}>
      <div className="dialog confirm-dialog" role="alertdialog" aria-label={title}>
        <DialogHead title={title} onClose={onCancel} />
        <p className="confirm-message">{message}</p>
        <div className="dialog-actions">
          <button type="button" className="btn" onClick={onCancel}>
            Cancel
          </button>
          <button
            type="button"
            className={danger ? "btn btn-danger-solid" : "btn btn-primary"}
            onClick={onConfirm}
          >
            {action}
          </button>
        </div>
      </div>
    </Modal>
  );
}
