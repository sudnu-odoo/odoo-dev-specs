import { useState } from "react";
import { reasonText, stateLabel, stateTone } from "../lib/moduleStates";
import type { Customization } from "../lib/bindings/Customization";
import type { ModuleStatus } from "../lib/bindings/ModuleStatus";
import type { ProjectDatabase } from "../lib/bindings/ProjectDatabase";

export interface ProjectDatabaseDetailsProps {
  database: ProjectDatabase;
  /** Null for a database outside projects. */
  project: string | null;
  busy: string | null;
  error: string | null;
  /** Absent when the details are shown on their own. */
  onBack?: () => void;
  onOpen: () => void;
  /** Install (or update) a customization on this database. */
  onInstall: (customization: Customization) => void;
}

/** One database of the project: every client module, where it stands and what to do about it. */
export default function ProjectDatabaseDetails({
  database: d,
  project,
  busy,
  error,
  onBack,
  onOpen,
  onInstall,
}: ProjectDatabaseDetailsProps) {
  const actionable = d.moduleStates.some(
    (m) => m.state.kind === "notInstalled" || m.state.kind === "updateReady",
  );
  const standard = !d.clientModules && !d.studio;
  return (
    <div className="database-details">
      {onBack && (
        <button type="button" className="btn-link database-details-back" onClick={onBack}>
          ← Databases
        </button>
      )}
      <div className="database-details-head">
        <div>
          <h2>
            {d.label} {d.isDefault && <span className="context-hint">★ default</span>}
          </h2>
          <p className="context-hint">
            {d.version} {d.enterprise ? "Enterprise" : "Community"} ·{" "}
            {project ? `in project ${project}` : "outside projects"} · used by {d.chats}{" "}
            {d.chats === 1 ? "chat" : "chats"}
          </p>
        </div>
        <button type="button" className="btn" disabled={busy !== null} onClick={onOpen}>
          {busy === "open" ? "Starting…" : "Open in browser"}
        </button>
      </div>

      {standard ? (
        <section className="database-details-section">
          <h3>Standard Odoo</h3>
          <p className="context-hint">
            No client modules or Studio customizations. Useful to compare with the client's setup.
          </p>
          <button
            type="button"
            className="btn"
            disabled={busy !== null}
            onClick={() => onInstall("clientModules")}
          >
            Install client modules
          </button>
        </section>
      ) : (
        <>
          <section className="database-details-section">
            <div className="database-details-section-head">
              <h3>Client modules</h3>
              {d.clientModules ? (
                actionable && (
                  <button
                    type="button"
                    className="btn"
                    disabled={busy !== null}
                    onClick={() => onInstall("clientModules")}
                  >
                    Install and update all
                  </button>
                )
              ) : (
                <button
                  type="button"
                  className="btn"
                  disabled={busy !== null}
                  onClick={() => onInstall("clientModules")}
                >
                  Install client modules
                </button>
              )}
            </div>
            {d.clientModules &&
              (d.moduleStates.length === 0 ? (
                <p className="context-hint">The project has no client modules yet.</p>
              ) : (
                <ul className="module-states" aria-label="Client modules">
                  {d.moduleStates.map((m) => (
                    <ModuleRow
                      key={m.name}
                      module={m}
                      disabled={busy !== null}
                      onInstall={() => onInstall("clientModules")}
                    />
                  ))}
                </ul>
              ))}
          </section>
          <section className="database-details-section">
            <div className="database-details-section-head">
              <h3>Studio customizations</h3>
              {d.studioState && d.studioState.kind !== "upToDate" && (
                <button
                  type="button"
                  className="btn"
                  disabled={busy !== null}
                  onClick={() => onInstall("studio")}
                >
                  {d.studioState.kind === "updateReady" ? "Update" : "Install"}
                </button>
              )}
            </div>
            <p className="context-hint">
              {d.studioState ? (
                <span className={`state state-${stateTone(d.studioState)}`}>{stateLabel(d.studioState)}</span>
              ) : d.studio ? (
                "The project has no Studio export yet."
              ) : (
                "Not included on this database."
              )}
            </p>
          </section>
        </>
      )}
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
  return (
    <li className="module-state-row">
      <code>{m.name}</code>
      <span className={`state state-${stateTone(s)}`}>{stateLabel(s)}</span>
      <span className="context-hint">
        {s.kind === "updateReady" && "Files changed. Update when you are ready."}
        {s.kind === "cantInstall" && reasonText(s.reason)}
        {s.kind === "removedFromFolder" && "Still installed on this database."}
      </span>
      <span>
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
            {showLog ? "Hide details" : "Details"}
          </button>
        )}
      </span>
      {showLog && s.kind === "cantInstall" && s.reason.kind === "odooError" && (
        <pre className="module-state-log">{s.reason.log}</pre>
      )}
    </li>
  );
}
