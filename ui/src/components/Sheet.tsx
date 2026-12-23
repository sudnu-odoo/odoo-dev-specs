import type { ReactNode } from "react";
import Modal, { SHEET_WIDTH } from "./Modal";

const FIT_WIDTH = "min(640px, 92vw)";
import { Icon } from "./Icon";

export interface SheetProps {
  title: string;
  /** Replaces the title, e.g. breadcrumbs. */
  heading?: ReactNode;
  onClose: () => void;
  /** At the right of the actions row: a view toggle or a count. */
  tools?: ReactNode;
  /** The sheet's create action, first in the actions row, like Odoo's New. */
  action?: ReactNode;
  lead?: string;
  /** Left of the actions row, not scrolled: a list's selection bar. */
  bar?: ReactNode;
  /** Under the body: notes, errors, a summary. */
  foot?: ReactNode;
  className?: string;
  /**
   * "list": one fixed size whatever it holds (files, artifacts, databases);
   * "fit": narrower, as tall as its content (instructions, memory).
   */
  size?: "list" | "fit";
  /** E.g. "list-body" for an edge-to-edge list. */
  bodyClassName?: string;
  children: ReactNode;
}

/**
 * Every browsing pop-up (files, artifacts, databases…): title and close on top; under
 * them a row with the selection bar on the left, view toggle and primary action on
 * the right; the body scrolls.
 */
export default function Sheet({
  title,
  heading,
  onClose,
  tools,
  action,
  lead,
  bar,
  foot,
  className = "",
  bodyClassName,
  size = "list",
  children,
}: SheetProps) {
  return (
    <Modal label={title} onClose={onClose} width={size === "fit" ? FIT_WIDTH : SHEET_WIDTH}>
      <SheetContent
        {...{ title, heading, onClose, tools, action, lead, bar, foot, className, bodyClassName, size }}
      >
        {children}
      </SheetContent>
    </Modal>
  );
}

/** A sheet's content, for a caller that owns the Modal. */
export function SheetContent({
  title,
  heading,
  onClose,
  tools,
  action,
  lead,
  bar,
  foot,
  className = "",
  bodyClassName = "",
  size = "list",
  children,
}: SheetProps) {
  return (
    <div className={`dialog sheet sheet-${size} ${className}`}>
      <div className="sheet-head">
        {heading ?? <h2>{title}</h2>}
        <div className="sheet-tools">
          <button
            type="button"
            className="icon-btn sheet-close"
            aria-label="Close"
            title="Close"
            onClick={onClose}
          >
            <Icon name="close" size={18} />
          </button>
        </div>
      </div>
      {lead && <p className="sheet-lead">{lead}</p>}
      {(bar || tools || action) && (
        <div className="sheet-actions">
          {action && <div className="sheet-actions-main">{action}</div>}
          <div className="sheet-actions-start">{bar}</div>
          {tools && <div className="sheet-actions-end">{tools}</div>}
        </div>
      )}
      <div className={`sheet-body ${bodyClassName}`}>{children}</div>
      {foot}
    </div>
  );
}

/** The centred empty state of a sheet. */
export function SheetEmpty({ title, hint }: { title: string; hint?: string }) {
  return (
    <div className="sheet-empty-state">
      <p className="sheet-empty-title">{title}</p>
      {hint && <p className="sheet-lead">{hint}</p>}
    </div>
  );
}

/** A form dialog's title and close button; its actions go at the bottom right. */
export function DialogHead({ title, onClose }: { title: string; onClose: () => void }) {
  return (
    <div className="sheet-head">
      <h2>{title}</h2>
      <button
        type="button"
        className="icon-btn sheet-close"
        aria-label="Close"
        title="Close"
        onClick={onClose}
      >
        <Icon name="close" size={18} />
      </button>
    </div>
  );
}
