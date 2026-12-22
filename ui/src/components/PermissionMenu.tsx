import type { Access } from "../lib/bindings/Access";
import { usePopover } from "../app/usePopover";
import { Icon, type IconName } from "./Icon";

// The icons Orca gives its permission modes (Lucide): a hand asks, a checked shield acts.
const MODES: { value: Access; title: string; detail: string; icon: IconName }[] = [
  {
    value: "askFirst",
    title: "Ask first",
    detail: "Installs the apps it needs; asks before making or changing records",
    icon: "hand",
  },
  {
    value: "auto",
    title: "Auto",
    detail: "May make sample records for screens; asks before anything destructive",
    icon: "shieldCheck",
  },
  {
    value: "readOnly",
    title: "Read only",
    detail: "Reads screens and source; never touches a database",
    icon: "eye",
  },
];

export interface PermissionMenuProps {
  access: Access;
  disabled?: boolean;
  onChange: (access: Access) => void;
}

/** What the AI may do on the session's database; its Odoo tools enforce it. */
export default function PermissionMenu({ access, disabled, onChange }: PermissionMenuProps) {
  const { open, setOpen, root } = usePopover();
  const current = MODES.find((m) => m.value === access) ?? MODES[1];
  return (
    <div className="model-menu" ref={root}>
      <button
        type="button"
        className="model-chip permission-chip"
        aria-label={`Permissions: ${current.title}`}
        title="What the AI may do on the database"
        aria-haspopup="menu"
        aria-expanded={open}
        disabled={disabled}
        onClick={() => setOpen((o) => !o)}
      >
        <Icon name={current.icon} size={13} />
        {current.title}
        <svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true">
          <path d="M3 4.5 6 7.5 9 4.5" fill="none" stroke="currentColor" strokeWidth="1.5" />
        </svg>
      </button>
      {open && (
        <div className="menu menu-up db-menu permission-menu" role="menu" aria-label="Permissions">
          <div className="menu-head" aria-hidden="true">
            On the database, the AI may
          </div>
          {MODES.map((m) => (
            <div
              key={m.value}
              role="menuitemradio"
              aria-checked={m.value === access}
              aria-label={m.title}
              tabIndex={0}
              className="menu-item menu-item-2line"
              onClick={() => {
                setOpen(false);
                if (m.value !== access) onChange(m.value);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  setOpen(false);
                  if (m.value !== access) onChange(m.value);
                }
              }}
            >
              <Icon name={m.icon} size={16} />
              <span className="menu-item-text">
                <span>{m.title}</span>
                <small>{m.detail}</small>
              </span>
              {m.value === access && (
                <span className="menu-check" aria-hidden="true">
                  ✓
                </span>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
