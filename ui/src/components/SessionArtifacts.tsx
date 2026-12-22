import { useEffect, useState, type ReactNode } from "react";
import type { PanelItem } from "../app/useSpecPanel";
import type { FileContent } from "../lib/bindings/FileContent";
import type { ProjectFile } from "../lib/bindings/ProjectFile";
import type { ProjectOverview } from "../lib/bindings/ProjectOverview";
import { Icon, type IconName } from "./Icon";
import Markdown from "./Markdown";

export interface ArtifactSource {
  overview: (project: string) => Promise<ProjectOverview>;
  openFile: (
    project: string,
    sessionId: string | null,
    name: string,
    output: boolean,
  ) => Promise<FileContent>;
  launchFile: (project: string, name: string, sessionId: string | null, output: boolean) => Promise<void>;
}

/** How a file kind looks in the list: an icon on a tinted tile, as in Orca. */
function kindOf(name: string): { icon: IconName; tone: string } {
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  if (["png", "jpg", "jpeg", "gif", "webp", "svg"].includes(ext)) return { icon: "eye", tone: "purple" };
  if (ext === "pdf") return { icon: "note", tone: "red" };
  if (["xlsx", "xls", "csv", "ods"].includes(ext)) return { icon: "grid", tone: "green" };
  if (["md", "txt", "docx", "doc", "odt"].includes(ext)) return { icon: "note", tone: "blue" };
  return { icon: "files", tone: "grey" };
}

function Row({
  icon,
  tone,
  label,
  meta,
  onOpen,
}: {
  icon: IconName;
  tone: string;
  label: string;
  meta?: string;
  onOpen: () => void;
}) {
  return (
    <li>
      <button type="button" className="artifact-item" onClick={onOpen}>
        <span className={`artifact-tile tone-${tone}`} aria-hidden="true">
          <Icon name={icon} size={16} />
        </span>
        <span className="artifact-item-label">{label}</span>
        {meta && <span className="artifact-item-meta">{meta}</span>}
      </button>
    </li>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="artifact-section" aria-label={title}>
      <h3>{title}</h3>
      <ul>{children}</ul>
    </section>
  );
}

/**
 * The session's artifacts, like Orca's side panel: its spec drawing and files,
 * the project's files, and the drawings of the project's other sessions.
 */
export function ArtifactList({
  project,
  sessionId,
  title,
  refreshKey,
  source,
  onShow,
}: {
  project: string;
  sessionId: string;
  title: string;
  /** Changes when the session may have made something new. */
  refreshKey?: unknown;
  source: ArtifactSource;
  onShow: (item: PanelItem) => void;
}) {
  const [overview, setOverview] = useState<ProjectOverview | null>(null);
  useEffect(() => {
    let current = true;
    // Sessions outside a project have only their drawing.
    (project ? source.overview(project) : Promise.reject())
      .then((o) => current && setOverview(o))
      .catch(() => current && setOverview({ drawings: [], files: [] }));
    return () => {
      current = false;
    };
  }, [project, sessionId, refreshKey, source]);

  if (!overview)
    return (
      <div className="artifact-panel-home">
        <div className="sheet-loading" role="status">
          <span className="spinner" aria-hidden="true" /> Loading artifacts…
        </div>
      </div>
    );
  const own = overview.drawings.find((d) => d.sessionId === sessionId);
  const others = overview.drawings.filter((d) => d.sessionId !== sessionId);
  const attached = overview.files.filter((f) => f.sessionId === sessionId && !f.output);
  const outputs = overview.files.filter((f) => f.sessionId === sessionId && f.output);
  const projectFiles = overview.files.filter((f) => f.sessionId === null);
  const file = (f: ProjectFile) => {
    const kind = kindOf(f.shown);
    return (
      <Row
        key={`${f.sessionId}/${f.output}/${f.name}`}
        {...kind}
        label={f.shown}
        onOpen={() =>
          onShow({ kind: "file", name: f.name, shown: f.shown, sessionId: f.sessionId, output: f.output })
        }
      />
    );
  };

  return (
    <div className="artifact-panel-home">
      <div className="artifact-panel-list">
        <Section title="This session">
          <Row
            icon="shapes"
            tone="pink"
            label="Spec drawing"
            meta={own ? `${own.elements} elements` : "Empty"}
            onOpen={() => onShow({ kind: "drawing", sessionId, title })}
          />
          {attached.map(file)}
        </Section>
        {outputs.length > 0 && <Section title="Outputs">{outputs.map(file)}</Section>}
        {projectFiles.length > 0 && <Section title="Project files">{projectFiles.map(file)}</Section>}
        {others.length > 0 && (
          <Section title="Other drawings in this project">
            {others.map((d) => (
              <Row
                key={d.sessionId}
                icon="shapes"
                tone="orange"
                label={d.title}
                meta={`${d.elements} elements`}
                onOpen={() => onShow({ kind: "drawing", sessionId: d.sessionId, title: d.title })}
              />
            ))}
          </Section>
        )}
        <p className="artifact-panel-hint">Open a drawing or file to see it here.</p>
      </div>
    </div>
  );
}

/** One file, read in the panel: text, a picture, or a PDF's first page. */
export function ArtifactFile({
  project,
  item,
  source,
}: {
  project: string;
  item: Extract<PanelItem, { kind: "file" }>;
  source: ArtifactSource;
}) {
  const [content, setContent] = useState<FileContent | { error: string } | null>(null);
  useEffect(() => {
    let current = true;
    setContent(null);
    source
      .openFile(project, item.sessionId, item.name, item.output)
      .then((c) => current && setContent(c))
      .catch((e) => current && setContent({ error: String(e) }));
    return () => {
      current = false;
    };
  }, [project, item.sessionId, item.name, item.output, source]);

  if (!content)
    return (
      <div className="sheet-loading" role="status">
        <span className="spinner" aria-hidden="true" /> Opening…
      </div>
    );
  if ("error" in content)
    return (
      <div className="artifact-placeholder">
        <p>No preview for this file here.</p>
        <button
          type="button"
          className="btn"
          onClick={() => void source.launchFile(project, item.name, item.sessionId, item.output)}
        >
          Open in its app
        </button>
      </div>
    );
  return (
    <div className="artifact-file">
      {content.image ? (
        <img src={content.image} alt={item.shown} />
      ) : /\.(md|xlsx|xls|xlsm|ods)$/i.test(item.name) ? (
        <div className="artifact-file-text">
          <Markdown text={content.text ?? ""} />
        </div>
      ) : (
        <pre className="artifact-file-text">{content.text}</pre>
      )}
    </div>
  );
}
