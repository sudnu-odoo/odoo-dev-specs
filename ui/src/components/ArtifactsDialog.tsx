import Modal from "./Modal";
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
export default function ArtifactsDialog({ drawings, loadScene, onOpen, onClose }: ArtifactsDialogProps) {
  return (
    <Modal label="Artifacts" onClose={onClose} width="860px">
      <div className="dialog sheet artifacts">
        <div className="sheet-head">
          <h2>Artifacts</h2>
          <div className="sheet-tools">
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
          ) : (
            <div className="drawing-grid" aria-label="Artifacts">
              {drawings.map((d) => (
                <button key={d.sessionId} type="button" className="drawing-card" onClick={() => onOpen(d)}>
                  <DrawingThumb title={d.title} load={() => loadScene(d.sessionId)} />
                  <span className="drawing-title">{d.title}</span>
                  <span className="context-hint">
                    Drawing · {d.elements} elements · {new Date(d.updatedAt).toLocaleDateString()}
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
