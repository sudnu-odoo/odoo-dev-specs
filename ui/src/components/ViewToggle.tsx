import { useState } from "react";
import { Icon } from "./Icon";

export type Layout = "grid" | "list";

/** A layout kept per pop-up across restarts. */
export function useLayout(key: string): [Layout, (next: Layout) => void] {
  const [layout, setLayout] = useState<Layout>(() =>
    localStorage.getItem(key) === "list" ? "list" : "grid",
  );
  return [
    layout,
    (next) => {
      setLayout(next);
      localStorage.setItem(key, next);
    },
  ];
}

/** Blocks or list, as two icon buttons. */
export default function ViewToggle({ layout, onChange }: { layout: Layout; onChange: (l: Layout) => void }) {
  return (
    <div className="view-toggle" role="radiogroup" aria-label="Show as" data-layout={layout}>
      <span className="view-toggle-thumb" aria-hidden="true" />
      {(["grid", "list"] as const).map((l) => (
        <button
          key={l}
          type="button"
          role="radio"
          aria-checked={layout === l}
          aria-label={l === "grid" ? "Blocks" : "List"}
          title={l === "grid" ? "Blocks" : "List"}
          onClick={() => onChange(l)}
        >
          <Icon name={l} size={16} />
        </button>
      ))}
    </div>
  );
}
