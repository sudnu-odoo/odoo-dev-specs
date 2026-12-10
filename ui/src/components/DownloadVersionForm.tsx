import { useState } from "react";
import type { OdooVersionsState } from "../app/useOdooVersions";
import type { Download } from "../app/useOdooDownloads";
import type { GithubStatus } from "../lib/types";
import VersionPicker from "./VersionPicker";

interface Props {
  versions: OdooVersionsState;
  github: GithubStatus | null;
  downloads: Record<string, Download>;
  onDownload: (version: string, enterprise: boolean) => void;
  onChooseFolder?: (version: string) => void;
  toolsReady?: boolean;
}

export default function DownloadVersionForm({
  versions,
  github,
  downloads,
  onDownload,
  onChooseFolder,
  toolsReady = true,
}: Props) {
  const [selected, setSelected] = useState("");
  const [communityOnly, setCommunityOnly] = useState(false);
  const installed = new Set(
    versions.downloaded.filter((v) => v.community.state === "ready").map((v) => v.version),
  );
  const available = versions.available.filter(
    (v) =>
      !installed.has(v) && !["starting", "running", "done"].includes(downloads[v]?.community?.state ?? ""),
  );
  const version = available.includes(selected) ? selected : (available[0] ?? "");
  const enterprise = !!github?.enterprise && !communityOnly;
  const busy = Object.values(downloads).some((d) =>
    [d.community, d.enterprise].some((step) => step?.state === "running" || step?.state === "starting"),
  );

  return (
    <div className="settings-card download-form">
      {versions.publishedLoading && !versions.available.length ? (
        <p role="status">Loading available versions…</p>
      ) : versions.publishedError && !versions.available.length ? (
        <div role="alert">
          Could not load Odoo versions: {versions.publishedError}
          <button className="btn btn-small" onClick={versions.reload}>
            Try again
          </button>
        </div>
      ) : !available.length ? (
        <p className="context-hint">No additional versions available.</p>
      ) : (
        <>
          <div className="settings-row">
            <div className="settings-row-text">
              <span>Odoo version</span>
              <small>Choose the version your client uses.</small>
            </div>
            <VersionPicker versions={available} value={version} onChange={setSelected} />
          </div>
          <div className="settings-row">
            <div className="settings-row-text">
              <span>Editions</span>
              <small>
                {github?.enterprise
                  ? "Enterprise also requires Community."
                  : "Enterprise requires a GitHub account with Odoo access."}
              </small>
            </div>
            <div className="segmented" role="radiogroup" aria-label="Editions to download">
              <button
                type="button"
                role="radio"
                aria-checked={!enterprise}
                onClick={() => setCommunityOnly(true)}
              >
                Community only
              </button>
              <button
                type="button"
                role="radio"
                aria-checked={enterprise}
                disabled={!github?.enterprise}
                onClick={() => setCommunityOnly(false)}
              >
                Community + Enterprise
              </button>
            </div>
          </div>
          {!toolsReady && <p className="download-hint">Install the tools above before downloading.</p>}
          {!github?.connected && (
            <p className="download-hint">Connect GitHub to download, or use an existing source folder.</p>
          )}
          <div className="settings-row settings-actions">
            {onChooseFolder && (
              <button
                className="btn btn-small"
                disabled={!version || busy}
                onClick={() => onChooseFolder(version)}
              >
                Use a folder…
              </button>
            )}
            <button
              className="btn btn-primary"
              disabled={!version || versions.loading || busy || !toolsReady || !github?.connected}
              onClick={() => onDownload(version, enterprise)}
            >
              Download
            </button>
          </div>
        </>
      )}
    </div>
  );
}
