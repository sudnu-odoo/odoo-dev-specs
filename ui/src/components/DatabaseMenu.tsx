import { appsText } from "../lib/odooApps";
import type { DatabaseInfo } from "../lib/types";
import { useState } from "react";
import { usePopover } from "../app/usePopover";

export interface DatabaseMenuProps {
  databases: DatabaseInfo[];
  /** The session's database; null = Auto. */
  selected: string | null;
  disabled?: boolean;
  onChange: (name: string | null) => void;
  onManage: () => void;
  /** Manage the client modules and Studio export of the chosen database. */
  onCustomize?: () => void;
  onCreate?: () => void;
  creating?: boolean;
  /** Open the chosen database in the browser, starting it when needed. */
  onOpen?: () => void;
  opening?: boolean;
  onStop?: () => void;
  /** Delete the chosen database, after the person confirms. */
  onDelete?: () => void;
  /** Other sessions using the chosen database: it cannot be deleted from here. */
  usedElsewhere?: number;
}

const SHOWN = 5;

const DbIcon = () => (
  <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
    <ellipse cx="8" cy="3.5" rx="5.5" ry="2" fill="none" stroke="currentColor" strokeWidth="1.3" />
    <path
      d="M2.5 3.5v9c0 1.1 2.5 2 5.5 2s5.5-.9 5.5-2v-9M2.5 8c0 1.1 2.5 2 5.5 2s5.5-.9 5.5-2"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.3"
    />
  </svg>
);

export default function DatabaseMenu({
  databases,
  selected,
  disabled,
  onChange,
  onManage,
  onCustomize,
  onCreate,
  creating = false,
  onOpen,
  opening = false,
  onStop,
  onDelete,
  usedElsewhere = 0,
}: DatabaseMenuProps) {
  const { open, setOpen, root } = usePopover();

  const current = databases.find((d) => d.name === selected);
  const label = creating
    ? "Creating database…"
    : current
      ? `${current.label} · ${current.version.replace(/^saas-/, "")}`
      : selected
        ? "Deleted database"
        : "No database";
  const pick = (name: string | null) => {
    setOpen(false);
    if (name !== selected) onChange(name);
  };
  const [query, setQuery] = useState("");
  const [all, setAll] = useState(false);
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const found = [...databases]
    .sort((a, b) => b.lastUsed - a.lastUsed)
    .filter((d) => {
      const text = `${d.label} ${d.name} ${d.version} ${appsText(d.modules)}`.toLowerCase();
      return words.every((w) => text.includes(w));
    });
  // Searching shows every match; otherwise the five most recent, and the chosen one.
  const shown = all || words.length ? found : found.filter((d, i) => i < SHOWN || d.name === selected);
  const hidden = found.length - shown.length;

  return (
    <div className="model-menu db-chip-group" ref={root}>
      <button
        type="button"
        className="model-chip"
        aria-label={`Database: ${label}`}
        title="Odoo database for this session's screenshots"
        aria-haspopup="menu"
        aria-expanded={open}
        disabled={disabled || creating}
        onClick={() => {
          if (!open) {
            setQuery("");
            setAll(false);
          }
          setOpen((o) => !o);
        }}
      >
        {creating ? <span className="spinner spinner-small" aria-hidden="true" /> : <DbIcon />}
        {label}
        {current && !creating && (
          <span className="db-chip-state" data-running={current.running || undefined}>
            <span className="database-dot" data-running={current.running ? "true" : undefined} />
            {opening ? "starting" : current.running ? "running" : "stopped"}
          </span>
        )}
        <svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true">
          <path d="M3 4.5 6 7.5 9 4.5" fill="none" stroke="currentColor" strokeWidth="1.5" />
        </svg>
      </button>
      {open && (
        <div className="menu menu-up db-menu" role="menu" aria-label="Database">
          <div role="group" className="menu-group">
            <Choice
              checked={!selected}
              onPick={() => pick(null)}
              title="No database"
              detail="When the AI needs Odoo, you pick the version and one is made"
            />
          </div>
          {current && (onOpen || onStop || onDelete) && (
            <div role="group" aria-label={current.label} className="menu-group">
              {onOpen && (
                <MenuAction
                  text={current.running ? "Open in browser" : "Start and open in browser"}
                  onRun={() => {
                    setOpen(false);
                    onOpen();
                  }}
                />
              )}
              {onStop && current.running && (
                <MenuAction
                  text="Stop"
                  onRun={() => {
                    setOpen(false);
                    onStop();
                  }}
                />
              )}
              {onDelete && (
                <MenuAction
                  text="Delete database…"
                  danger
                  disabledReason={
                    usedElsewhere
                      ? `${usedElsewhere} other session${usedElsewhere > 1 ? "s use" : " uses"} it`
                      : undefined
                  }
                  onRun={() => {
                    setOpen(false);
                    onDelete();
                  }}
                />
              )}
            </div>
          )}
          {databases.length > 0 && (
            <div role="group" aria-label="Your databases" className="menu-group db-choices">
              <div className="menu-head" aria-hidden="true">
                Your databases
              </div>
              {databases.length > 0 && (
                <input
                  autoFocus
                  className="menu-search"
                  aria-label="Search databases"
                  placeholder="Search names, versions or apps…"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && found[0]) pick(found[0].name);
                  }}
                />
              )}
              <div className="menu-scroll">
                {shown.map((d) => (
                  <Choice
                    key={d.name}
                    checked={d.name === selected}
                    onPick={() => pick(d.name)}
                    title={d.label}
                    detail={`${d.version} · ${appsText(d.modules)}`}
                  />
                ))}
                {words.length > 0 && found.length === 0 && <p className="menu-empty">No database matches.</p>}
              </div>
              {hidden > 0 && (
                <button type="button" className="menu-item menu-link" onClick={() => setAll(true)}>
                  Show all ({databases.length})
                </button>
              )}
            </div>
          )}
          <div className="menu-group">
            {onCreate && (
              <button
                type="button"
                role="menuitem"
                className="menu-item menu-link"
                onClick={() => {
                  setOpen(false);
                  onCreate();
                }}
              >
                New database…
              </button>
            )}
            {onCustomize && current && (
              <button
                type="button"
                role="menuitem"
                className="menu-item menu-link"
                onClick={() => {
                  setOpen(false);
                  onCustomize();
                }}
              >
                Client modules and Studio…
              </button>
            )}
            <button
              type="button"
              role="menuitem"
              className="menu-item menu-link"
              onClick={() => {
                setOpen(false);
                onManage();
              }}
            >
              Manage databases…
            </button>
          </div>
        </div>
      )}
    </div>
  );
}

function Choice({
  checked,
  onPick,
  title,
  detail,
}: {
  checked: boolean;
  onPick: () => void;
  title: string;
  detail: string;
}) {
  return (
    <div
      role="menuitemradio"
      aria-checked={checked}
      aria-label={title}
      tabIndex={0}
      className="menu-item menu-item-2line"
      onClick={onPick}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onPick();
        }
      }}
    >
      <span className="menu-item-text">
        <span>{title}</span>
        <small>{detail}</small>
      </span>
      {checked && (
        <span className="menu-check" aria-hidden="true">
          ✓
        </span>
      )}
    </div>
  );
}

function MenuAction({
  text,
  danger,
  disabledReason,
  onRun,
}: {
  text: string;
  danger?: boolean;
  /** Why it cannot run now; shown and announced instead of running. */
  disabledReason?: string;
  onRun: () => void;
}) {
  return (
    <button
      type="button"
      role="menuitem"
      className={"menu-item menu-link" + (danger ? " menu-danger" : "")}
      aria-disabled={disabledReason ? true : undefined}
      title={disabledReason}
      onClick={() => !disabledReason && onRun()}
    >
      {text}
      {disabledReason && <small className="menu-note">{disabledReason}</small>}
    </button>
  );
}
