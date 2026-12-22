import { useState, type ReactNode } from "react";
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
  /** Absent when the details are not in a side panel. */
  onClose?: () => void;
  onOpen: () => void;
  onStop?: () => void;
  /** Install (or update) a customization on this database. */
  onInstall: (customization: Customization) => void;
  /** Where the person changes the custom modules and the Studio import. */
  customizations?: ReactNode;
}

/** One database: what it is, every custom module and where it stands, and what to do about it. */
export default function ProjectDatabaseDetails({
  database: d,
  busy,
  error,
  onClose,
  onOpen,
  onStop,
  onInstall,
  customizations,
}: ProjectDatabaseDetailsProps) {
  const pending = d.moduleStates.some(
    (m) => m.state.kind === "notInstalled" || m.state.kind === "updateReady",
  );
  return (
    <section className="database-details" aria-label={`${d.label} details`}>
      <header className="database-details-head">
        <div>
          <h2>{d.label}</h2>
          <code className="database-details-id">{d.name}</code>
        </div>
        {onClose && (
          <button
            type="button"
            className="icon-btn"
            aria-label="Close details"
            title="Close"
            onClick={onClose}
          >
            <Icon name="close" size={18} />
          </button>
        )}
      </header>

      <dl className="database-facts">
        <Fact term="Version" value={`${d.version} ${d.enterprise ? "Enterprise" : "Community"}`} />
        <Fact term="Status" value={d.running ? "Running" : "Stopped"} />
        <Fact term="Size" value={d.sizeBytes ? sizeText(d.sizeBytes) : "—"} />
        <Fact term="Custom code" value={d.customLines ? `${d.customLines.toLocaleString()} lines` : "—"} />
        <Fact term="Sessions" value={String(d.chats)} />
        <Fact term="Last used" value={d.lastUsed ? usedText(d.lastUsed) : "—"} />
      </dl>

      <div className="database-details-actions">
        <button type="button" className="btn btn-primary" disabled={busy !== null} onClick={onOpen}>
          {busy === "open" ? "Starting…" : "Open in browser"}
        </button>
        {d.running && onStop && (
          <button type="button" className="btn" disabled={busy !== null} onClick={onStop}>
            Stop
          </button>
        )}
      </div>

      {customizations && <div className="database-details-customizations">{customizations}</div>}

      <section className="database-details-section">
        <div className="database-details-section-head">
          <h3>Custom modules</h3>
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
      </section>

      <section className="database-details-section">
        <div className="database-details-section-head">
          <h3>Studio import</h3>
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
        {d.studioState ? (
          <span className={`state state-${stateTone(d.studioState)}`}>{stateLabel(d.studioState)}</span>
        ) : (
          <p className="context-hint">
            {d.studio ? "No Studio import yet." : "Not installed on this database."}
          </p>
        )}
      </section>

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

function Fact({ term, value }: { term: string; value: string }) {
  return (
    <div>
      <dt>{term}</dt>
      <dd>{value}</dd>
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
