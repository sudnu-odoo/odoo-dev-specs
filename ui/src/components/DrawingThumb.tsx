import { useEffect, useRef, useState } from "react";

export interface DrawingThumbProps {
  /** Loads the drawing's .excalidraw document. */
  load: () => Promise<string>;
  title: string;
}

/** A small picture of a drawing, made when its card comes into view. */
export default function DrawingThumb({ load, title }: DrawingThumbProps) {
  const ref = useRef<HTMLDivElement>(null);
  const [src, setSrc] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    let done = false;
    const make = async () => {
      if (done) return;
      done = true;
      try {
        // Loaded only when a preview is drawn: Excalidraw is large.
        const { exportToSvg } = await import("@excalidraw/excalidraw");
        const scene = JSON.parse(await load());
        const svg = await exportToSvg({
          elements: (scene.elements ?? []).filter((e: { isDeleted?: boolean }) => !e.isDeleted),
          appState: { exportBackground: true, viewBackgroundColor: "#ffffff" },
          files: scene.files ?? {},
          exportPadding: 16,
          // A card is too small to read the text: no fonts to embed, much faster.
          skipInliningFonts: true,
        });
        const text = new XMLSerializer().serializeToString(svg);
        setSrc(URL.createObjectURL(new Blob([text], { type: "image/svg+xml" })));
      } catch {
        setFailed(true);
      }
    };
    if (typeof IntersectionObserver === "undefined") {
      void make();
      return;
    }
    const seen = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) {
        seen.disconnect();
        void make();
      }
    });
    seen.observe(el);
    return () => seen.disconnect();
  }, [load]);

  useEffect(() => () => void (src && URL.revokeObjectURL(src)), [src]);

  return (
    <div ref={ref} className="drawing-thumb">
      {src ? (
        <img src={src} alt={`Drawing of ${title}`} />
      ) : (
        <span className="context-hint">{failed ? "No preview" : "Loading…"}</span>
      )}
    </div>
  );
}
