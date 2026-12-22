import { newestFirst } from "../lib/versions";
import { versionLabel } from "../lib/versions";

export interface VersionQuestionProps {
  /** The versions whose source is on this computer. */
  versions: string[];
  /** The version the AI asked for, offered first. */
  suggested: string | null;
  /** "Creating database 19.0 named …" while it is made. */
  progress: string | null;
  error: string | null;
  onPick: (version: string) => void;
}

/** The AI needs Odoo and the session has no database: which version to make it in. */
export default function VersionQuestion({
  versions,
  suggested,
  progress,
  error,
  onPick,
}: VersionQuestionProps) {
  const sorted = newestFirst(versions);
  const offered =
    suggested && sorted.includes(suggested) ? [suggested, ...sorted.filter((v) => v !== suggested)] : sorted;
  return (
    <div className="version-question" role="group" aria-label="Odoo version for the database">
      {progress ? (
        <p role="status" className="version-question-progress">
          <span className="spinner spinner-small" aria-hidden="true" /> {progress}
        </p>
      ) : (
        <>
          <p className="version-question-text">The AI needs an Odoo database. Which version?</p>
          {offered.length === 0 ? (
            <p className="context-hint">No Odoo source on this computer yet: add a version in Settings.</p>
          ) : (
            <div className="version-question-choices">
              {offered.map((v) => (
                <button
                  key={v}
                  type="button"
                  className={"btn btn-small" + (v === offered[0] ? " btn-primary" : "")}
                  onClick={() => onPick(v)}
                >
                  {versionLabel(v)}
                </button>
              ))}
            </div>
          )}
        </>
      )}
      {error && (
        <p role="alert" className="version-question-error">
          {error}
        </p>
      )}
    </div>
  );
}
