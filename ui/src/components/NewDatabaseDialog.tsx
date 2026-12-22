import { useEffect, useState, type FormEvent, type ReactNode } from "react";
import Modal from "./Modal";
import { DialogHead } from "./Sheet";
import { ODOO_APPS, ODOO_VERSIONS } from "../lib/odooApps";
import type { DatabaseForm, NewDatabase } from "../lib/types";

/** A small centred dialog (new database, rename, duplicate). */
export function Dialog({
  title,
  onClose,
  children,
}: {
  title: string;
  onClose: () => void;
  children: ReactNode;
}) {
  return (
    <Modal label={title} onClose={onClose}>
      <div className="dialog">
        <DialogHead title={title} onClose={onClose} />
        {children}
      </div>
    </Modal>
  );
}

/** What a project gives a new database to install; absent outside projects. */
export interface IncludeChoices {
  /** How many client modules the project has (0: none to offer). */
  clientModules: number;
  hasStudio: boolean;
  /** The project's name, for the suggested label. */
  project: string;
}

export interface Included {
  clientModules: boolean;
  studio: boolean;
}

/** "Acme client setup" when it gets the client's customizations, else "Acme standard". */
function projectLabel(project: string, included: Included): string {
  return `${project} ${included.clientModules || included.studio ? "client setup" : "standard"}`;
}

/** The "New database" form: suggested name, version, edition, apps, demo data. */
export default function NewDatabaseDialog({
  defaultVersion,
  versions: local = [],
  formFor,
  include,
  onCancel,
  onCreate,
}: {
  defaultVersion: string;
  /** The versions on this computer; the list falls back to the usual ones when empty. */
  versions?: string[];
  formFor: (version: string) => Promise<DatabaseForm>;
  /** In a project: offer to install its client modules and Studio customizations. */
  include?: IncludeChoices;
  onCancel: () => void;
  onCreate: (db: NewDatabase, included: Included) => void;
}) {
  const choices = local.length ? local : ODOO_VERSIONS;
  const [label, setLabel] = useState("");
  // Until the user types a name, the next free one is suggested ("db-19-3").
  const [named, setNamed] = useState(false);
  const [version, setVersion] = useState(choices.includes(defaultVersion) ? defaultVersion : choices[0]);
  const [modules, setModules] = useState<string[]>([]);
  const [demoData, setDemoData] = useState(true);
  const [form, setForm] = useState<DatabaseForm | null>(null);
  const [enterprise, setEnterprise] = useState(false);
  // The client's setup is the usual reason to make a database in a project.
  const [included, setIncluded] = useState<Included>({
    clientModules: (include?.clientModules ?? 0) > 0,
    studio: include?.hasStudio ?? false,
  });
  const choose = (next: Included) => {
    setIncluded(next);
    if (include && !named) setLabel(projectLabel(include.project, next));
  };

  useEffect(() => {
    let current = true;
    formFor(version).then((f) => {
      if (!current) return;
      setForm(f);
      // Enterprise when the computer has it, like the assistant's own databases.
      setEnterprise(f.enterpriseAvailable);
      if (!named) setLabel(include ? projectLabel(include.project, included) : f.suggestedLabel);
    });
    return () => {
      current = false;
    };
    // `named` is read once per version change on purpose.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [formFor, version]);

  function submit(e: FormEvent) {
    e.preventDefault();
    if (label.trim()) onCreate({ label: label.trim(), version, modules, demoData, enterprise }, included);
  }
  const toggle = (m: string) => setModules((ms) => (ms.includes(m) ? ms.filter((x) => x !== m) : [...ms, m]));
  const enterpriseOff = form !== null && !form.enterpriseAvailable;

  return (
    <Dialog title="New database" onClose={onCancel}>
      <form className="dialog-form" onSubmit={submit} onKeyDown={(e) => e.key === "Escape" && onCancel()}>
        <label className="dialog-field">
          <span>Name</span>
          <input
            autoFocus
            value={label}
            placeholder="e.g. Sales demo"
            onFocus={(e) => e.target.select()}
            onChange={(e) => {
              setNamed(true);
              setLabel(e.target.value);
            }}
          />
        </label>
        <label className="dialog-field">
          <span>Odoo version</span>
          <select value={version} onChange={(e) => setVersion(e.target.value)}>
            {choices.map((v) => (
              <option key={v}>{v}</option>
            ))}
          </select>
        </label>
        <div className="dialog-field">
          <div className="dialog-field-row">
            <span>Edition</span>
            <div className="segmented" role="radiogroup" aria-label="Edition">
              <button
                type="button"
                role="radio"
                aria-checked={!enterprise}
                onClick={() => setEnterprise(false)}
              >
                Community
              </button>
              <button
                type="button"
                role="radio"
                aria-checked={enterprise}
                disabled={enterpriseOff}
                title={
                  enterpriseOff ? `No enterprise source for Odoo ${version} on this computer` : undefined
                }
                onClick={() => setEnterprise(true)}
              >
                Enterprise
              </button>
            </div>
          </div>
          {enterpriseOff && (
            <small className="dialog-hint">
              Enterprise is not set up for Odoo {version} on this computer.
            </small>
          )}
        </div>
        {include && (include.clientModules > 0 || include.hasStudio) && (
          <fieldset className="dialog-field">
            <legend>Include</legend>
            {include.clientModules > 0 && (
              <label className="dialog-check">
                <input
                  type="checkbox"
                  checked={included.clientModules}
                  onChange={(e) => choose({ ...included, clientModules: e.target.checked })}
                />
                Client modules <span className="dialog-hint">{include.clientModules}</span>
              </label>
            )}
            {include.hasStudio && (
              <label className="dialog-check">
                <input
                  type="checkbox"
                  checked={included.studio}
                  onChange={(e) => choose({ ...included, studio: e.target.checked })}
                />
                Studio customizations
              </label>
            )}
            <small className="dialog-hint">Uncheck both for a standard database.</small>
          </fieldset>
        )}
        <fieldset className="dialog-field">
          <legend>Apps</legend>
          <div className="app-chips">
            {ODOO_APPS.map((a) => (
              <button
                type="button"
                key={a.module}
                className="app-chip"
                aria-pressed={modules.includes(a.module)}
                onClick={() => toggle(a.module)}
              >
                {a.label}
              </button>
            ))}
          </div>
        </fieldset>
        <div className="dialog-field dialog-field-row">
          <span>Demo data</span>
          <div className="segmented" role="radiogroup" aria-label="Demo data">
            {[true, false].map((on) => (
              <button
                type="button"
                key={String(on)}
                role="radio"
                aria-checked={demoData === on}
                onClick={() => setDemoData(on)}
              >
                {on ? "On" : "Off"}
              </button>
            ))}
          </div>
        </div>
        <div className="dialog-actions">
          <button type="button" className="btn" onClick={onCancel}>
            Cancel
          </button>
          <button type="submit" className="btn btn-primary" disabled={!label.trim()}>
            Create
          </button>
        </div>
      </form>
    </Dialog>
  );
}
