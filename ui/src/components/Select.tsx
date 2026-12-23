import { useEffect, useState, type KeyboardEvent } from "react";
import { usePopover } from "../app/usePopover";
import { Icon } from "./Icon";

/**
 * A choice among a few values, drawn like an Odoo many2one: an underlined field with
 * a caret, and a list under it. Replaces the native select, which the system draws
 * in its own colours.
 */
export default function Select({
  label,
  value,
  options,
  onChange,
  disabled = false,
}: {
  /** The field's name, for screen readers. */
  label: string;
  value: string;
  options: string[];
  onChange: (value: string) => void;
  disabled?: boolean;
}) {
  const { open, setOpen, root } = usePopover();
  const [active, setActive] = useState(0);
  useEffect(() => {
    if (open) setActive(Math.max(0, options.indexOf(value)));
  }, [open, options, value]);

  const pick = (v: string) => {
    setOpen(false);
    if (v !== value) onChange(v);
  };
  function onKeyDown(e: KeyboardEvent) {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (!open) return setOpen(true);
      const step = e.key === "ArrowDown" ? 1 : -1;
      setActive((i) => (i + step + options.length) % options.length);
    } else if (open && (e.key === "Enter" || e.key === " ")) {
      e.preventDefault();
      pick(options[active]);
    } else if (open && e.key === "Escape") {
      // Close the list only, not the dialog around it.
      e.stopPropagation();
      setOpen(false);
    }
  }

  return (
    <div className="select" ref={root}>
      <button
        type="button"
        role="combobox"
        className="select-field"
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={open}
        disabled={disabled}
        onClick={() => setOpen((o) => !o)}
        onKeyDown={onKeyDown}
      >
        <span>{value}</span>
        <Icon name="chevron" size={14} />
      </button>
      {open && (
        <ul className="menu select-menu" role="listbox" aria-label={label}>
          {options.map((o, i) => (
            <li
              key={o}
              role="option"
              aria-selected={o === value}
              className="menu-item"
              data-active={i === active || undefined}
              onMouseEnter={() => setActive(i)}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => pick(o)}
            >
              {o}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
