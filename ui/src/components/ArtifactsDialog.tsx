import Sheet, { SheetEmpty } from "./Sheet";
import ViewToggle, { useLayout } from "./ViewToggle";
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
  const [layout, setLayout] = useLayout("artifactsLayout");
  const date = (ms: number) => new Date(ms).toLocaleDateString();
  return (
    <Sheet
      title="Artifacts"
      className="artifacts"
      onClose={onClose}
      tools={drawings.length > 0 && <ViewToggle layout={layout} onChange={setLayout} />}
    >
      {drawings.length === 0 ? (
        <SheetEmpty
          title="No artifacts"
          hint="Drawings and files the AI makes in this project's sessions appear here."
        />
      ) : layout === "list" ? (
        <ul className="artifact-list layout-swap-list" aria-label="Artifacts">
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
        <div className="drawing-grid layout-swap-grid" aria-label="Artifacts">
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
    </Sheet>
  );
}
