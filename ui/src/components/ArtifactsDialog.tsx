import { useState } from "react";
import Modal, { SHEET_WIDTH } from "./Modal";
import DrawingThumb from "./DrawingThumb";
import { Icon } from "./Icon";
import type { Drawing } from "../lib/bindings/Drawing";

export interface ArtifactsDialogProps {
  drawings: Drawing[];
  loadScene: (sessionId: string) => Promise<string>;
  onOpen: (drawing: Drawing) => void;
  onClose: () => void;
}

/** What the AI made in the project's sessions; a drawing opens in its own window. */
type Layout = "grid" | "list";
const LAYOUT_KEY = "artifactsLayout";

export default function ArtifactsDialog({ drawings, loadScene, onOpen, onClose }: ArtifactsDialogProps) {
  const [layout, setLayoutState] = useState<Layout>(() =>
    localStorage.getItem(LAYOUT_KEY) === "list" ? "list" : "grid",
  );
  const setLayout = (next: Layout) => {
    setLayoutState(next);
    localStorage.setItem(LAYOUT_KEY, next);
  };
  const date = (ms: number) => new Date(ms).toLocaleDateString();
  return (
    <Modal label="Artifacts" onClose={onClose} width={SHEET_WIDTH}>
      <div className="dialog sheet artifacts">
        <div className="sheet-head">
          <h2>Artifacts</h2>
          <div className="sheet-tools">
            <div className="segmented" role="radiogroup" aria-label="Show as">
              {(["grid", "list"] as const).map((l) => (
                <button
                  key={l}
                  type="button"
                  role="radio"
                  aria-checked={layout === l}
                  aria-label={l === "grid" ? "Blocks" : "List"}
                  title={l === "grid" ? "Blocks" : "List"}
                  className="icon-btn"
                  onClick={() => setLayout(l)}
                >
                  <Icon name={l} size={16} />
                </button>
              ))}
            </div>
            <button
              type="button"
              className="icon-btn sheet-close"
              aria-label="Close"
              title="Close"
              onClick={onClose}
            >
              <Icon name="close" size={18} />
            </button>
          </div>
        </div>
        <div className="sheet-body">
          {drawings.length === 0 ? (
            <p className="sheet-empty">
              Drawings and files the AI makes in this project's sessions appear here.
            </p>
          ) : layout === "list" ? (
            <ul className="artifact-list" aria-label="Artifacts">
              {drawings.map((d) => (
                <li key={d.sessionId}>
                  <button type="button" className="artifact-row" onClick={() => onOpen(d)}>
                    <Icon name="shapes" />
                    <span className="artifact-row-title">{d.title}</span>
                    <span className="context-hint">Drawing · {d.elements} elements</span>
                    <span className="context-hint artifact-row-date">{date(d.updatedAt)}</span>
                  </button>
                </li>
              ))}
            </ul>
          ) : (
            <div className="drawing-grid" aria-label="Artifacts">
              {drawings.map((d) => (
                <button key={d.sessionId} type="button" className="drawing-card" onClick={() => onOpen(d)}>
                  <DrawingThumb title={d.title} load={() => loadScene(d.sessionId)} />
                  <span className="drawing-title">{d.title}</span>
                  <span className="context-hint">
                    Drawing · {d.elements} elements · {date(d.updatedAt)}
                  </span>
                </button>
              ))}
            </div>
          )}
        </div>
      </div>
    </Modal>
  );
}
