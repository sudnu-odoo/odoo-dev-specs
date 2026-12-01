import { useState } from "react";
import { type Download, type DownloadStep, useOdooDownloads } from "../app/useOdooDownloads";
import { useOdooVersions } from "../app/useOdooVersions";
import { useGithub, useVersionActions } from "../app/useVersionActions";
import { sizeText } from "../lib/odooApps";
import type { Edition, VersionInfo } from "../lib/types";
import { versionLabel } from "./HostingMenu";
import { usePopover } from "../app/usePopover";

const edition = (v: VersionInfo) =>
  [
    v.community.state === "ready" ? "Community" : null,
    v.enterprise.state === "ready" ? "Enterprise" : null,
    v.community.state === "ready" && v.community.linked ? "your own folder" : null,
  ]
    .filter(Boolean)
    .join(" + ");

/** Where a version's files are: its folder, or each edition's when they differ. */
function whereText(v: VersionInfo): string {
  const c = v.communityPath;
  const e = v.enterprisePath;
  const parent = (p: string) => p.replace(/\/[^/]+\/?$/, "");
  if (c && e && parent(c) === parent(e)) return parent(c);
  return [c, e].filter(Boolean).join(" · ");
}

function updatedText(ms: number): string {
  if (!ms) return "never updated";
  const days = Math.floor((Date.now() - ms) / 86_400_000);
  return days <= 0 ? "updated today" : days === 1 ? "updated yesterday" : `updated ${days} days ago`;
}

function stepText(which: Edition, step: DownloadStep): string {
  const name = which === "community" ? "Community" : "Enterprise";
  switch (step.state) {
    case "starting":
      return `${name}: starting…`;
    case "running":
      return step.progress === null
        ? `${name}: ${step.message.replace(/…$/, "").toLowerCase()}…`
        : `${name}: downloading… ${step.progress}%`;
    case "done":
      return `${name}: ready`;
    case "noAccess":
      return `${name}: no access (needs a GitHub account with Odoo Enterprise access)`;
    default:
      return `${name}: failed (${step.message})`;
  }
}

/** A download's steps in one line, e.g. "Community: ready · Enterprise: downloading… 40%". */
function downloadText(d: Download): string {
  return (["community", "enterprise"] as const)
    .filter((which) => d[which])
    .map((which) => stepText(which, d[which]!))
    .join(" · ");
}

/**
 * The Odoo versions on this computer, in Settings: each with where its files are, its
 * size and last update, Update now and Remove. Another version can be downloaded
 * (Community, then Enterprise, each with its progress) or taken from a folder.
 */
export default function VersionsPage() {
  const versions = useOdooVersions();
  const [adding, setAdding] = useState("");
  const { downloads, download, addEnterprise, inProgress } = useOdooDownloads(versions.reload);
  const { busy, error, update, remove, chooseFolders } = useVersionActions(versions.reload);
  const { github, connect } = useGithub();
  // Enterprise is downloaded only when the GitHub account can read it; the person
  // may still choose Community only.
  const [communityOnly, setCommunityOnly] = useState(false);
  const canEnterprise = !!github?.enterprise;
  const withEnterprise = canEnterprise && !communityOnly;

  const here = new Set(versions.downloaded.map((v) => v.version));
  // Versions being downloaded show in the list right away, before they are here.
  const pending = Object.keys(downloads).filter((v) => !here.has(v));
  const addable = versions.available.filter((v) => !here.has(v) && !downloads[v]);
  const folder = versions.downloadsFolder;

  return (
    <>
      <h2>Odoo versions</h2>
      <p className="settings-lead">
        Downloaded when a session needs them and updated every week by themselves.
        {folder && (
          <>
            {" "}
            Downloads go to <code>{folder}/&lt;version&gt;/odoo</code> (Community) and{" "}
            <code>/enterprise</code> (Enterprise).
          </>
        )}
      </p>
      {error && (
        <div role="alert" className="banner-error">
          {error}
        </div>
      )}
      <div className="settings-card">
        {versions.downloaded.map((v) => {
          const d = downloads[v.version];
          const own = v.community.state === "ready" && v.community.linked;
          return (
            <div
              key={v.version}
              className="settings-row"
              role="group"
              aria-label={`Odoo ${versionLabel(v.version)}`}
              aria-busy={inProgress(v.version) || !!busy[v.version] || undefined}
            >
              <div className="settings-row-text">
                <span>Odoo {versionLabel(v.version)}</span>
                <small>
                  {busy[v.version] ?? `${edition(v)} · ${sizeText(v.sizeBytes)} · ${updatedText(v.updated)}`}
                </small>
                <small className="settings-path">{whereText(v)}</small>
                {d && <small>{downloadText(d)}</small>}
              </div>
              {(inProgress(v.version) || busy[v.version]) && <span className="spinner" aria-hidden="true" />}
              {!own && canEnterprise && v.community.state === "ready" && v.enterprise.state !== "ready" && (
                <button
                  className="btn btn-small"
                  disabled={!!busy[v.version] || inProgress(v.version)}
                  onClick={() => addEnterprise(v.version)}
                >
                  Add Enterprise
                </button>
              )}
              <button
                className="btn btn-small"
                disabled={!!busy[v.version] || inProgress(v.version) || own}
                onClick={() => update(v.version)}
              >
                Update now
              </button>
              {!own && (
                <button
                  className="btn btn-small"
                  disabled={!!busy[v.version] || inProgress(v.version)}
                  onClick={() => chooseFolders(v.version)}
                >
                  Use a folder…
                </button>
              )}
              <button
                className="btn btn-small"
                disabled={!!busy[v.version] || inProgress(v.version)}
                onClick={() => remove(v.version)}
              >
                Remove
              </button>
            </div>
          );
        })}
        {pending.map((version) => (
          <div
            key={version}
            className="settings-row"
            role="group"
            aria-label={`Odoo ${versionLabel(version)}`}
            aria-busy={inProgress(version) || undefined}
          >
            <div className="settings-row-text">
              <span>Odoo {versionLabel(version)}</span>
              <small>{downloadText(downloads[version])}</small>
              {folder && <small className="settings-path">{`${folder}/${version}`}</small>}
            </div>
            {inProgress(version) && <span className="spinner" aria-hidden="true" />}
          </div>
        ))}
        {versions.loading && (
          <div className="settings-row settings-muted" role="status">
            <span className="spinner" aria-hidden="true" /> Looking for the versions on this computer…
          </div>
        )}
        {!versions.loading && versions.downloaded.length === 0 && pending.length === 0 && (
          <div className="settings-row settings-muted">No version yet.</div>
        )}
      </div>
      <h3>Download from GitHub</h3>
      <div className="settings-card">
        <div className="settings-row" role="group" aria-label="GitHub">
          <div className="settings-row-text">
            <span>GitHub</span>
            <small>
              {github?.connected
                ? "Connected: versions can be downloaded and are updated every week."
                : "Optional: only needed to download versions. A window shows a code for github.com/login/device."}
            </small>
            {github?.connected && (
              <small>
                {github.enterprise
                  ? "Odoo Enterprise: this account has access."
                  : "Odoo Enterprise: no access with this account, so only Community can be downloaded."}
              </small>
            )}
          </div>
          {github && !github.connected && (
            <button className="btn btn-small" disabled={!github.installed} onClick={connect}>
              Connect GitHub
            </button>
          )}
        </div>
      </div>
      <h3>Add a version</h3>
      <div className="settings-card">
        {versions.publishedLoading && versions.available.length === 0 ? (
          <div className="settings-row settings-muted" role="status">
            <span className="spinner" aria-hidden="true" /> Loading the versions Odoo publishes…
          </div>
        ) : versions.publishedError && versions.available.length === 0 ? (
          <div className="settings-row settings-muted">
            Could not get the versions from GitHub: {versions.publishedError} The versions above keep working;
            downloading needs GitHub.
          </div>
        ) : addable.length === 0 ? (
          <div className="settings-row settings-muted">Every version Odoo publishes is here.</div>
        ) : (
          <>
            <div className="settings-row">
              <div className="settings-row-text">
                <span>Version</span>
                <small>
                  Downloaded from GitHub, or taken from a folder you already have (e.g. from odev).
                </small>
              </div>
              <VersionPicker versions={addable} value={adding} onChange={setAdding} />
            </div>
            <div className="settings-row">
              <div className="settings-row-text">
                <span>Editions</span>
                <small>
                  {canEnterprise
                    ? "Enterprise needs Community: both are downloaded, one after the other."
                    : "Enterprise needs a GitHub account with access to Odoo Enterprise."}
                </small>
              </div>
              <div className="segmented" role="radiogroup" aria-label="Editions to download">
                <button
                  type="button"
                  role="radio"
                  aria-checked={withEnterprise}
                  disabled={!canEnterprise}
                  onClick={() => setCommunityOnly(false)}
                >
                  Community + Enterprise
                </button>
                <button
                  type="button"
                  role="radio"
                  aria-checked={!withEnterprise}
                  onClick={() => setCommunityOnly(true)}
                >
                  Community only
                </button>
              </div>
            </div>
            <div className="settings-row settings-actions">
              <button
                className="btn btn-small"
                disabled={!adding}
                onClick={async () => {
                  const version = adding;
                  setAdding("");
                  await chooseFolders(version);
                }}
              >
                Use a folder…
              </button>
              <button
                className="btn btn-small btn-primary"
                disabled={!adding}
                onClick={() => {
                  download(adding, withEnterprise);
                  setAdding("");
                }}
              >
                Download
              </button>
            </div>
          </>
        )}
      </div>
    </>
  );
}

/**
 * The version to add, in the app's own list: a system dropdown is drawn below the
 * button and cut off at the window's edge. This one scrolls, and opens upward when
 * there is no room below.
 */
function VersionPicker({
  versions,
  value,
  onChange,
}: {
  versions: string[];
  value: string;
  onChange: (version: string) => void;
}) {
  const { open, setOpen, root } = usePopover();
  const [up, setUp] = useState(false);

  function toggle() {
    const box = root.current?.getBoundingClientRect();
    // The list is at most 260 px tall: open it where it fits.
    if (box) setUp(window.innerHeight - box.bottom < 270 && box.top > window.innerHeight - box.bottom);
    setOpen((o) => !o);
  }

  return (
    <div className="version-picker" ref={root}>
      <button
        type="button"
        className="btn btn-small version-picker-button"
        aria-label={`Version to add: ${value ? versionLabel(value) : "none chosen"}`}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={toggle}
      >
        {value ? versionLabel(value) : "Choose…"}
        <svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true">
          <path d="M3 4.5 6 7.5 9 4.5" fill="none" stroke="currentColor" strokeWidth="1.5" />
        </svg>
      </button>
      {open && (
        <ul
          className={"menu version-list" + (up ? " version-list-up" : "")}
          role="listbox"
          aria-label="Versions Odoo publishes"
        >
          {versions.map((v) => (
            <li
              key={v}
              role="option"
              aria-selected={v === value}
              className="menu-item"
              tabIndex={0}
              onClick={() => {
                onChange(v);
                setOpen(false);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  onChange(v);
                  setOpen(false);
                }
              }}
            >
              {versionLabel(v)}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
