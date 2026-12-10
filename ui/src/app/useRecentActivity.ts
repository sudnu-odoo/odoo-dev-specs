import { useCallback, useEffect, useRef, useState } from "react";
import type { ProjectInfo, SessionMeta } from "../lib/types";

const KEY = "recent-workspace-activity";
const LIMIT = 2048;

function readActivity(): Record<string, number> {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    if (!stored || typeof stored !== "object" || Array.isArray(stored)) return {};
    return Object.fromEntries(
      Object.entries(stored).filter(([, at]) => typeof at === "number" && Number.isFinite(at) && at >= 0),
    );
  } catch {
    return {};
  }
}

export function useRecentActivity(projects: ProjectInfo[]) {
  const [activity, setActivity] = useState(readActivity);
  const lastVisit = useRef(0);
  useEffect(() => {
    try {
      localStorage.setItem(KEY, JSON.stringify(activity));
    } catch {
      // Recent ordering still works when browser storage is unavailable.
    }
  }, [activity]);

  const visit = useCallback((project: string, sessionId?: string) => {
    const at = Math.max(Date.now(), lastVisit.current + 1);
    lastVisit.current = at;
    setActivity((current) =>
      Object.fromEntries(
        Object.entries({ ...current, [`p:${project}`]: at, ...(sessionId ? { [`s:${sessionId}`]: at } : {}) })
          .sort((a, b) => b[1] - a[1])
          .slice(0, LIMIT),
      ),
    );
  }, []);
  const sessionLastUsed = (session: SessionMeta) =>
    Math.max(activity[`s:${session.id}`] ?? 0, session.updated_at);
  const sorted = projects.map((project) => ({
    ...project,
    sessions: [...project.sessions].sort(
      (a, b) => sessionLastUsed(b) - sessionLastUsed(a) || a.id.localeCompare(b.id),
    ),
  }));
  const projectLastUsed = (project: ProjectInfo) =>
    project.sessions.reduce(
      (latest, session) => Math.max(latest, sessionLastUsed(session)),
      activity[`p:${project.name}`] ?? 0,
    );
  sorted.sort((a, b) => projectLastUsed(b) - projectLastUsed(a) || a.name.localeCompare(b.name));
  return { projects: sorted, visit, sessionLastUsed };
}
