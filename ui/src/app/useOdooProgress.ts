import { useEffect, useState } from "react";
import { api } from "../lib/api";

/**
 * What the chat's Odoo action is waiting for while a reply runs, e.g.
 * "Installing client modules… 2 of 5". The AI's tools run in their own process,
 * so this asks every second rather than being told.
 */
export function useOdooProgress(sessionId: string | null, running: boolean): string | null {
  const [progress, setProgress] = useState<string | null>(null);
  useEffect(() => {
    if (!sessionId || !running) {
      setProgress(null);
      return;
    }
    let live = true;
    const ask = () =>
      api
        .odooProgress(sessionId)
        .then((p) => live && setProgress(p))
        .catch(() => live && setProgress(null));
    void ask();
    const timer = setInterval(ask, 1000);
    return () => {
      live = false;
      clearInterval(timer);
    };
  }, [sessionId, running]);
  return progress;
}
