import { useCallback, useEffect, useState } from "react";
import Modal from "./Modal";
import ProjectContextDialog, { type ProjectContextActions } from "./ProjectContextDialog";
import ProjectDatabaseDetails from "./ProjectDatabaseDetails";
import type { ProjectDatabaseActions } from "./ProjectDatabases";
import type { ProjectDatabase } from "../lib/bindings/ProjectDatabase";

export interface DatabaseCustomizationsActions
  extends ProjectContextActions,
    Pick<ProjectDatabaseActions, "projectDatabases" | "installCustomization" | "openDatabase"> {
  /** The owner name under which this database keeps its client modules and Studio export. */
  ownCustomizations: (database: string) => Promise<string>;
}

export interface DatabaseCustomizationsProps {
  database: string;
  actions: DatabaseCustomizationsActions;
  onClose: () => void;
}

/**
 * Client modules and Studio customizations for a database outside projects:
 * the same upload and import flow, module states and actions as a project database.
 */
export default function DatabaseCustomizations({ database, actions, onClose }: DatabaseCustomizationsProps) {
  const [owner, setOwner] = useState<string | null>(null);
  const [details, setDetails] = useState<ProjectDatabase | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    actions.ownCustomizations(database).then(setOwner, (e) => setError(String(e)));
  }, [actions, database]);

  const reload = useCallback(async () => {
    if (!owner) return;
    try {
      const all = await actions.projectDatabases(owner);
      setDetails(all.find((d) => d.name === database) ?? null);
    } catch (e) {
      setError(String(e));
    }
  }, [actions, owner, database]);
  useEffect(() => void reload(), [reload]);

  const run = async (what: string, action: () => Promise<void>) => {
    setBusy(what);
    setError(null);
    try {
      await action();
      await reload();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  return (
    <Modal label="Client modules and Studio" onClose={onClose} width="720px">
      <div className="dialog database-customizations">
        <h2>Client modules and Studio</h2>
        {owner && (
          <ProjectContextDialog
            project={owner}
            actions={actions}
            onClose={onClose}
            embedded
            rows={["modules", "studio"]}
            installTarget="this database"
            onChanged={() => void reload()}
          />
        )}
        {details ? (
          <ProjectDatabaseDetails
            database={details}
            busy={busy}
            error={error}
            onOpen={() => run("open", () => actions.openDatabase(database))}
            onInstall={(customization) =>
              run("install", () => actions.installCustomization(owner ?? "", [database], customization))
            }
          />
        ) : (
          error && (
            <div role="alert" className="dialog-error">
              {error}
            </div>
          )
        )}
        <div className="dialog-actions">
          <button type="button" className="btn btn-primary" onClick={onClose}>
            Done
          </button>
        </div>
      </div>
    </Modal>
  );
}
