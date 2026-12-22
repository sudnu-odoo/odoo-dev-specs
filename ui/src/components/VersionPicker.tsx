import { useState } from "react";
import { usePopover } from "../app/usePopover";
import { versionLabel } from "../lib/versions";

export default function VersionPicker({
  versions,
  value,
  onChange,
}: {
  versions: string[];
  value: string;
  onChange: (version: string) => void;
}) {
  const { open, setOpen, root } = usePopover();
  const [up, setUp] = useState(false);

  function toggle() {
    const box = root.current?.getBoundingClientRect();
    // The list is at most 260 px tall: open it where it fits.
    if (box) setUp(window.innerHeight - box.bottom < 270 && box.top > window.innerHeight - box.bottom);
    setOpen((o) => !o);
  }

  return (
    <div className="version-picker" ref={root}>
      <button
        type="button"
        className="btn btn-small version-picker-button"
        aria-label={`Version to add: ${value ? versionLabel(value) : "none chosen"}`}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={toggle}
      >
        {value ? versionLabel(value) : "Choose…"}
        <svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true">
          <path d="M3 4.5 6 7.5 9 4.5" fill="none" stroke="currentColor" strokeWidth="1.5" />
        </svg>
      </button>
      {open && (
        <ul
          className={"menu version-list" + (up ? " version-list-up" : "")}
          role="listbox"
          aria-label="Versions Odoo publishes"
        >
          {versions.map((v) => (
            <li
              key={v}
              role="option"
              aria-selected={v === value}
              className="menu-item"
              tabIndex={0}
              onClick={() => {
                onChange(v);
                setOpen(false);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  onChange(v);
                  setOpen(false);
                }
              }}
            >
              {versionLabel(v)}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
