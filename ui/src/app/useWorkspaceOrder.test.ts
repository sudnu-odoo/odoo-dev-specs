import { act, renderHook } from "@testing-library/react";
import { expect, it } from "vitest";
import { useWorkspaceOrder } from "./useWorkspaceOrder";
import type { ProjectInfo, SessionMeta } from "../lib/types";

const session = (id: string, updated_at: number): SessionMeta => ({
  id,
  title: id,
  updated_at,
  created_at: updated_at,
  started: false,
  provider: "claude",
  conversation_id: null,
  access: "auto" as const,
  database: null,
  hosting: null,
  version: null,
});

it("preserves manual ordering through updates and restarts and puts new projects first", () => {
  localStorage.clear();
  const initial: ProjectInfo[] = [
    { name: "Alpha", sessions: [session("one", 20), session("two", 10)] },
    { name: "Beta", sessions: [] },
  ];
  const first = renderHook(({ projects }) => useWorkspaceOrder(projects), {
    initialProps: { projects: initial },
  });
  act(() => first.result.current.reorderProject("Beta", "Alpha"));
  act(() => first.result.current.reorderSession("two", "one"));
  const changed = [{ ...initial[0], sessions: [session("one", 999), session("two", 10)] }, initial[1]];
  first.rerender({ projects: changed });
  expect(first.result.current.projects.map((p) => p.name)).toEqual(["Beta", "Alpha"]);
  expect(first.result.current.projects[1].sessions.map((s) => s.id)).toEqual(["two", "one"]);
  first.unmount();
  const next = renderHook(({ projects }) => useWorkspaceOrder(projects), {
    initialProps: { projects: changed },
  });
  expect(next.result.current.projects[0].name).toBe("Beta");
  expect(next.result.current.projects[1].sessions[0].id).toBe("two");
  act(() => next.result.current.addProject("New"));
  next.rerender({ projects: [...changed, { name: "New", sessions: [] }] });
  expect(next.result.current.projects.map((p) => p.name)).toEqual(["New", "Beta", "Alpha"]);
  act(() => next.result.current.reorderProject("New", "Alpha", true));
  expect(next.result.current.projects.map((p) => p.name)).toEqual(["Beta", "Alpha", "New"]);
  next.unmount();
  localStorage.clear();
});
