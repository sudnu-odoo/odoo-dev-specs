import { act, renderHook } from "@testing-library/react";
import { expect, it } from "vitest";
import { useRecentActivity } from "./useRecentActivity";
import type { ProjectInfo, SessionMeta } from "../lib/types";

const session = (id: string, updated_at: number): SessionMeta => ({
  id,
  title: id,
  updated_at,
  created_at: updated_at,
  started: false,
  provider: "",
  conversation_id: null,
  database: null,
  hosting: null,
  version: null,
});

it("remembers visits and sorts projects and sessions without changing edit timestamps", () => {
  localStorage.clear();
  const projects: ProjectInfo[] = [
    { name: "Alpha", sessions: [session("old", 10), session("new", 20)] },
    { name: "Beta", sessions: [] },
  ];
  const first = renderHook(() => useRecentActivity(projects));
  expect(first.result.current.projects[0].sessions[0].id).toBe("new");
  act(() => first.result.current.visit("Beta"));
  expect(first.result.current.projects[0].name).toBe("Beta");
  act(() => first.result.current.visit("Alpha", "old"));
  expect(first.result.current.projects[0].name).toBe("Alpha");
  expect(first.result.current.projects[0].sessions[0].id).toBe("old");
  expect(projects[0].sessions[0].updated_at).toBe(10);
  first.unmount();
  const reopened = renderHook(() => useRecentActivity(projects));
  expect(reopened.result.current.projects[0].sessions[0].id).toBe("old");
  localStorage.clear();
});
