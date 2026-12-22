import { useState, type ReactNode } from "react";

export interface SessionHeaderProps {
  project: string;
  title: string;
  specOpen: boolean;
  onToggleSpec: () => void;
  /** More buttons on the right (e.g. open the spec in its own window). */
  actions?: ReactNode;
  /** Go to the project's page. */
  onOpenProject?: () => void;
  /** Rename the session; the title is edited in place. */
  onRename?: (title: string) => void;
}

/** The open session's title bar: "Client / Session", and the button showing the spec. */
export default function SessionHeader({
  project,
  title,
  specOpen,
  onToggleSpec,
  actions,
  onOpenProject,
  onRename,
}: SessionHeaderProps) {
  const [draft, setDraft] = useState<string | null>(null);
  const finish = () => {
    const next = draft?.trim();
    setDraft(null);
    if (next && next !== title) onRename?.(next);
  };
  return (
    <header className="session-header">
      <h1 className="session-crumbs" aria-label={`${project} / ${title}`}>
        {onOpenProject ? (
          <button
            type="button"
            className="session-crumb-project session-crumb-link"
            aria-label={`Open project ${project}`}
            title={`Open ${project}`}
            onClick={onOpenProject}
          >
            {project}
          </button>
        ) : (
          <span className="session-crumb-project">{project}</span>
        )}
        <span className="session-crumb-sep" aria-hidden="true">
          /
        </span>
        {draft !== null ? (
          <input
            className="session-crumb-input"
            aria-label="Session name"
            autoFocus
            value={draft}
            size={Math.max(8, draft.length + 1)}
            onFocus={(e) => e.target.select()}
            onChange={(e) => setDraft(e.target.value)}
            onBlur={finish}
            onKeyDown={(e) => {
              if (e.key === "Enter") finish();
              if (e.key === "Escape") setDraft(null);
            }}
          />
        ) : onRename ? (
          <button
            type="button"
            className="session-crumb-title session-crumb-link"
            aria-label={`Rename ${title}`}
            title="Rename"
            onClick={() => setDraft(title)}
          >
            {title}
          </button>
        ) : (
          <span className="session-crumb-title">{title}</span>
        )}
      </h1>
      <div className="session-header-actions">
        {actions}
        <button
          className="btn btn-small spec-toggle"
          aria-pressed={specOpen}
          title={`${specOpen ? "Hide" : "Show"} the artifacts (Ctrl+B)`}
          onClick={onToggleSpec}
        >
          <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
            <rect
              x="1.5"
              y="2.5"
              width="13"
              height="11"
              rx="2"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.3"
            />
            <path d="M9.5 2.5v11" stroke="currentColor" strokeWidth="1.3" />
          </svg>
          Artifacts
          <kbd>Ctrl B</kbd>
        </button>
      </div>
    </header>
  );
}
