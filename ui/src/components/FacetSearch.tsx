import { useId, useState } from "react";
import { Icon } from "./Icon";

export interface SearchField {
  key: string;
  /** Shown as "Search <label> for: …" and on the facet, e.g. "Version". */
  label: string;
}

/** One field searched for one or more texts; its texts are alternatives. */
export interface Facet {
  field: string;
  values: string[];
}

/** Whether `text` holds every facet's field: a facet matches when any of its texts is found. */
export function matchesFacets(facets: Facet[], text: (field: string) => string): boolean {
  return facets.every((f) => {
    const haystack = text(f.field).toLowerCase();
    return f.values.some((v) => haystack.includes(v.toLowerCase()));
  });
}

/**
 * Odoo's search box: typing offers to search each field for the text, and a
 * choice becomes a facet. Facets on different fields must all match; a second
 * text on the same field widens that facet ("Version: 18 or 19").
 */
export default function FacetSearch({
  fields,
  facets,
  onChange,
  label,
  placeholder = "Search…",
}: {
  fields: SearchField[];
  facets: Facet[];
  onChange: (facets: Facet[]) => void;
  label: string;
  placeholder?: string;
}) {
  const [text, setText] = useState("");
  const [active, setActive] = useState(0);
  const list = useId();
  const typed = text.trim();
  const open = typed.length > 0;

  const add = (field: string) => {
    if (!typed) return;
    const existing = facets.find((f) => f.field === field);
    onChange(
      existing
        ? facets.map((f) =>
            f === existing && !f.values.includes(typed) ? { ...f, values: [...f.values, typed] } : f,
          )
        : [...facets, { field, values: [typed] }],
    );
    setText("");
    setActive(0);
  };
  const labelOf = (key: string) => fields.find((f) => f.key === key)?.label ?? key;

  return (
    <div className="facet-search">
      <Icon name="search" size={15} />
      {facets.map((f) => (
        <span key={f.field} className="facet">
          <span className="facet-field">{labelOf(f.field)}</span>
          <span className="facet-values">{f.values.join(" or ")}</span>
          <button
            type="button"
            className="facet-remove"
            aria-label={`Remove ${labelOf(f.field)} filter`}
            onClick={() => onChange(facets.filter((x) => x !== f))}
          >
            ✕
          </button>
        </span>
      ))}
      <input
        type="search"
        role="combobox"
        aria-label={label}
        aria-expanded={open}
        aria-controls={list}
        aria-activedescendant={open ? `${list}-${active}` : undefined}
        aria-autocomplete="list"
        placeholder={facets.length ? "" : placeholder}
        value={text}
        onChange={(e) => {
          setText(e.target.value);
          setActive(0);
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" && open) {
            e.preventDefault();
            setActive((a) => (a + 1) % fields.length);
          } else if (e.key === "ArrowUp" && open) {
            e.preventDefault();
            setActive((a) => (a - 1 + fields.length) % fields.length);
          } else if (e.key === "Enter" && open) {
            e.preventDefault();
            add(fields[active].key);
          } else if (e.key === "Escape" && open) {
            e.preventDefault();
            e.stopPropagation();
            setText("");
          } else if (e.key === "Backspace" && !text && facets.length) {
            onChange(facets.slice(0, -1));
          }
        }}
      />
      {open && (
        <ul id={list} role="listbox" className="menu facet-options" aria-label="Search in">
          {fields.map((f, i) => (
            <li
              key={f.key}
              id={`${list}-${i}`}
              role="option"
              aria-selected={i === active}
              className="menu-item"
              onMouseEnter={() => setActive(i)}
              // Before the input's blur, so the click lands.
              onMouseDown={(e) => {
                e.preventDefault();
                add(f.key);
              }}
            >
              <span>
                Search <b>{f.label}</b> for: <i>{typed}</i>
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
