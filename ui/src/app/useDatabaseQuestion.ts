import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import { useOdooProgress } from "./useOdooProgress";

export interface DatabaseQuestion {
  /** The version the AI asked for; null when the AI waits for nothing. */
  waiting: string | null;
  progress: string | null;
  error: string | null;
  create: (version: string) => Promise<boolean>;
}

/**
 * After a reply, whether the AI stopped because the session has no database;
 * then the person picks a version and the app makes the database, showing
 * "Creating database 19.0 named …" while it works.
 */
export function useDatabaseQuestion(sessionId: string | null, running: boolean): DatabaseQuestion {
  const [waiting, setWaiting] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const progress = useOdooProgress(sessionId, creating);

  useEffect(() => {
    setWaiting(null);
    setError(null);
    if (!sessionId || running) return;
    let live = true;
    api
      .sessionWaitsForDatabase(sessionId)
      .then((v) => live && setWaiting(v === null ? null : v || "19.0"))
      .catch(() => live && setWaiting(null));
    return () => {
      live = false;
    };
  }, [sessionId, running]);

  const create = useCallback(
    async (version: string) => {
      if (!sessionId) return false;
      setCreating(true);
      setError(null);
      try {
        await api.createSessionDatabase(sessionId, version);
        setWaiting(null);
        return true;
      } catch (e) {
        setError(String(e));
        return false;
      } finally {
        setCreating(false);
      }
    },
    [sessionId],
  );

  return { waiting, progress: creating ? (progress ?? "Creating database…") : null, error, create };
}
