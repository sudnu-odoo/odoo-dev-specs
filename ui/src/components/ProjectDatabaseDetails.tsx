import { useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { Icon } from "./Icon";
import { reasonText, stateLabel, stateTone } from "../lib/moduleStates";
import { sizeText, usedText } from "../lib/odooApps";
import type { Customization } from "../lib/bindings/Customization";
import type { ModuleStatus } from "../lib/bindings/ModuleStatus";
import type { ProjectDatabase } from "../lib/bindings/ProjectDatabase";

export interface ProjectDatabaseDetailsProps {
  database: ProjectDatabase;
  busy: string | null;
  error: string | null;
  onOpen: () => void;
  onStop?: () => void;
  /** Make it the database new sessions of the project use. */
  onSetDefault?: () => void;
  /** Install (or update) a customization on this database. */
  onInstall: (customization: Customization) => void;
  /** Where the person changes the custom modules and the Studio import. */
  /** Where the project's custom modules or Studio import are changed, per tab. */
  customizations?: (row: "modules" | "studio") => ReactNode;
}

type Tab = "modules" | "studio";

/**
 * One database as an Odoo form: actions on top, its facts as a strip of
 * stats, and a tab for its custom modules and one for its Studio import.
 */
export default function ProjectDatabaseDetails({
  database: d,
  busy,
  error,
  onOpen,
  onStop,
  onSetDefault,
  onInstall,
  customizations,
}: ProjectDatabaseDetailsProps) {
  const [tab, setTab] = useState<Tab>("modules");
  // The panel slides in from the side of the tab that was picked.
  const [from, setFrom] = useState<"left" | "right" | null>(null);
  const pick = (next: Tab) => {
    if (next === tab) return;
    setFrom(next === "studio" ? "right" : "left");
    setTab(next);
  };
  const tabs = useRef<HTMLDivElement>(null);
  const [bar, setBar] = useState<{ left: number; width: number } | null>(null);
  useLayoutEffect(() => {
    const el = tabs.current?.querySelector<HTMLElement>('[aria-selected="true"]');
    if (el) setBar({ left: el.offsetLeft, width: el.offsetWidth });
  }, [tab, d.moduleStates.length]);
  const pending = d.moduleStates.some(
    (m) => m.state.kind === "notInstalled" || m.state.kind === "updateReady",
  );
  return (
    <section className="database-form" aria-label={`${d.label} details`}>
      <div className="database-form-actions">
        <button type="button" className="btn btn-primary" disabled={busy !== null} onClick={onOpen}>
          <Icon name="external" size={14} /> {busy === "open" ? "Starting…" : "Open in browser"}
        </button>
        {d.running && onStop && (
          <button type="button" className="btn" disabled={busy !== null} onClick={onStop}>
            Stop
          </button>
        )}
        {onSetDefault && !d.isDefault && (
          <button type="button" className="btn" disabled={busy !== null} onClick={onSetDefault}>
            Set as default
          </button>
        )}
      </div>

      <header className="database-form-title">
        <h3>{d.label}</h3>
        {d.isDefault && (
          <span className="tag" title="New sessions in this project use it">
            Default
          </span>
        )}
        <code className="database-details-id">{d.name}</code>
      </header>

      <dl className="database-stats">
        <Stat term="Version" value={`${d.version} ${d.enterprise ? "Enterprise" : "Community"}`} />
        <Stat term="Status" value={d.running ? "Running" : "Stopped"} running={d.running} />
        <Stat term="Size" value={d.sizeBytes ? sizeText(d.sizeBytes) : "—"} />
        <Stat term="Custom code" value={d.customLines ? `${d.customLines.toLocaleString()} lines` : "—"} />
        <Stat term="Sessions" value={String(d.chats)} />
        <Stat term="Last used" value={d.lastUsed ? usedText(d.lastUsed) : "—"} />
      </dl>

      <div
        ref={tabs}
        className="form-tabs"
        role="tablist"
        aria-label="Customizations"
        style={
          bar
            ? ({ "--bar-left": `${bar.left}px`, "--bar-width": `${bar.width}px` } as CSSProperties)
            : undefined
        }
      >
        <button
          type="button"
          role="tab"
          aria-selected={tab === "modules"}
          className="form-tab"
          onClick={() => pick("modules")}
        >
          Custom modules <span className="project-count">{d.moduleStates.length}</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "studio"}
          className="form-tab"
          onClick={() => pick("studio")}
        >
          Studio import
        </button>
      </div>

      <div key={tab} className={`form-tab-panel${from ? ` slide-from-${from}` : ""}`} role="tabpanel">
        {tab === "modules" ? (
          <>
            <div className="form-tab-tools">
              {(pending || !d.clientModules) && (
                <button
                  type="button"
                  className="btn btn-small"
                  disabled={busy !== null}
                  onClick={() => onInstall("clientModules")}
                >
                  {d.clientModules ? "Install and update all" : "Install custom modules"}
                </button>
              )}
            </div>
            {!d.clientModules ? (
              <p className="context-hint">Not installed on this database.</p>
            ) : d.moduleStates.length === 0 ? (
              <p className="context-hint">No custom modules yet.</p>
            ) : (
              <ul className="module-states" aria-label="Custom modules">
                {d.moduleStates.map((m) => (
                  <ModuleRow
                    key={m.name}
                    module={m}
                    disabled={busy !== null}
                    onInstall={() => onInstall("clientModules")}
                  />
                ))}
              </ul>
            )}
          </>
        ) : (
          <div className="form-tab-tools form-tab-studio">
            {d.studioState ? (
              <span className={`state state-${stateTone(d.studioState)}`}>{stateLabel(d.studioState)}</span>
            ) : (
              <p className="context-hint">
                {d.studio ? "No Studio import yet." : "Not installed on this database."}
              </p>
            )}
            {(!d.studio || (d.studioState && d.studioState.kind !== "upToDate")) && (
              <button
                type="button"
                className="btn btn-small"
                disabled={busy !== null}
                onClick={() => onInstall("studio")}
              >
                {d.studioState?.kind === "updateReady" ? "Update" : "Install"}
              </button>
            )}
          </div>
        )}
        {customizations && <div className="database-details-customizations">{customizations(tab)}</div>}
      </div>

      {busy === "install" && (
        <p role="status" className="context-hint">
          Installing… this can take a few minutes.
        </p>
      )}
      {error && (
        <div role="alert" className="dialog-error">
          {error}
        </div>
      )}
    </section>
  );
}

function Stat({ term, value, running }: { term: string; value: string; running?: boolean }) {
  return (
    <div className="database-stat">
      <dt>{term}</dt>
      <dd>
        {running !== undefined && (
          <span className="database-dot" data-running={running ? "true" : undefined} aria-hidden="true" />
        )}
        {value}
      </dd>
    </div>
  );
}

function ModuleRow({
  module: m,
  disabled,
  onInstall,
}: {
  module: ModuleStatus;
  disabled: boolean;
  onInstall: () => void;
}) {
  const [showLog, setShowLog] = useState(false);
  const s = m.state;
  const note =
    s.kind === "updateReady"
      ? "Files changed."
      : s.kind === "cantInstall"
        ? reasonText(s.reason)
        : s.kind === "removedFromFolder"
          ? "Still installed on this database."
          : null;
  return (
    <li className="module-state-row">
      <code>{m.name}</code>
      <span className={`state state-${stateTone(s)}`}>{stateLabel(s)}</span>
      <span className="module-state-action">
        {s.kind === "notInstalled" && (
          <button type="button" className="btn btn-small" disabled={disabled} onClick={onInstall}>
            Install
          </button>
        )}
        {s.kind === "updateReady" && (
          <button type="button" className="btn btn-small" disabled={disabled} onClick={onInstall}>
            Update now
          </button>
        )}
        {s.kind === "cantInstall" && s.reason.kind === "odooError" && (
          <button type="button" className="btn btn-small" onClick={() => setShowLog((v) => !v)}>
            {showLog ? "Hide log" : "Log"}
          </button>
        )}
      </span>
      {note && <span className="module-state-note">{note}</span>}
      {showLog && s.kind === "cantInstall" && s.reason.kind === "odooError" && (
        <pre className="module-state-log">{s.reason.log}</pre>
      )}
    </li>
  );
}
