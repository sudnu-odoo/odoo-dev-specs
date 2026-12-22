import { useCallback, useEffect, useState } from "react";

const KEY = "specPanelOpen";

/** What the side panel shows: the session's artifacts, or one of them. */
export type PanelItem =
  | { kind: "list" }
  | { kind: "drawing"; sessionId: string; title: string }
  | { kind: "file"; name: string; shown: string; sessionId: string | null; output: boolean };

function remembered(): boolean {
  try {
    return localStorage.getItem(KEY) === "true";
  } catch {
    return false;
  }
}

/**
 * The side panel: hidden at first so the chat has the room. Ctrl+B (Cmd+B on a Mac)
 * or the header button shows the session's artifacts; whether it is open is
 * remembered on this computer.
 */
export function useSpecPanel() {
  const [open, setOpenState] = useState(remembered);
  useEffect(() => {
    try {
      localStorage.setItem(KEY, String(open));
    } catch {
      // Not remembered this time; nothing else depends on it.
    }
  }, [open]);
  const [item, setItem] = useState<PanelItem>({ kind: "list" });
  const setOpen = useCallback((value: boolean) => setOpenState(value), []);
  const toggle = useCallback(() => {
    setOpenState((o) => {
      if (!o) setItem({ kind: "list" });
      return !o;
    });
  }, []);
  /** Open the panel on one artifact (or the list). */
  const show = useCallback((next: PanelItem) => {
    setItem(next);
    setOpenState(true);
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "b") {
        e.preventDefault();
        toggle();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [toggle]);

  /** Back to the list, without opening or closing the panel. */
  const back = useCallback(() => setItem({ kind: "list" }), []);
  return { open, setOpen, toggle, item, show, back };
}
