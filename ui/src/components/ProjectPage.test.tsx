import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import ProjectPage, { type ProjectPageActions } from "./ProjectPage";
import type { ProjectInfo } from "../lib/types";

vi.mock("./DrawingThumb", () => ({ default: ({ title }: { title: string }) => <div>thumb {title}</div> }));

const project = {
  name: "Acme",
  sessions: [
    {
      id: "s1",
      title: "Approvals",
      provider: "claude",
      created_at: 1,
      updated_at: 1764800000000,
      started: true,
    },
    {
      id: "s2",
      title: "Credit hold",
      provider: "claude",
      created_at: 1,
      updated_at: 1764900000000,
      started: true,
    },
  ],
} as unknown as ProjectInfo;

function actions(): ProjectPageActions {
  return {
    load: vi.fn(async () => ({ instructions: "", memory: "", database: null, files: [], modules: [] })),
    saveInstructions: vi.fn(),
    addFile: vi.fn(),
    removeFile: vi.fn(),
    importModules: vi.fn(),
    removeModule: vi.fn(),
    pickFile: vi.fn(),
    pickFolder: vi.fn(),
    overview: vi.fn(async () => ({
      drawings: [{ sessionId: "s1", title: "Approvals", updatedAt: 1764800000000, elements: 42 }],
      files: [
        { name: "kickoff.md", shown: "kickoff.md", sessionId: null, sessionTitle: null, bytes: 10 },
        {
          name: "quotation.md",
          shown: "quotation.pdf",
          sessionId: "s1",
          sessionTitle: "Approvals",
          bytes: 99,
        },
      ],
    })),
    openFile: vi.fn(async () => ({ text: "Page 1 text", image: null })),
    loadScene: vi.fn(async () => "{}"),
  } as unknown as ProjectPageActions;
}

describe("ProjectPage", () => {
  it("lists the sessions, newest first, and opens one", async () => {
    const onOpen = vi.fn();
    render(
      <ProjectPage project={project} actions={actions()} onOpenSession={onOpen} onNewSession={vi.fn()} />,
    );
    const rows = within(screen.getByRole("list", { name: "Sessions" })).getAllByRole("button");
    expect(rows.map((r) => r.textContent)).toEqual([
      expect.stringContaining("Credit hold"),
      expect.stringContaining("Approvals"),
    ]);
    await userEvent.click(rows[1]);
    expect(onOpen).toHaveBeenCalledWith({ project: "Acme", sessionId: "s1" });
  });

  it("shows every drawing as a card that opens its session", async () => {
    const onOpen = vi.fn();
    render(
      <ProjectPage project={project} actions={actions()} onOpenSession={onOpen} onNewSession={vi.fn()} />,
    );
    await userEvent.click(await screen.findByRole("tab", { name: /Drawings 1/ }));
    expect(screen.getByText("thumb Approvals")).toBeTruthy();
    expect(screen.getByText(/42 elements/)).toBeTruthy();
    await userEvent.click(screen.getByText("thumb Approvals"));
    expect(onOpen).toHaveBeenCalledWith({ project: "Acme", sessionId: "s1" });
  });

  it("lists every file with where it comes from, and opens one", async () => {
    const a = actions();
    render(<ProjectPage project={project} actions={a} onOpenSession={vi.fn()} onNewSession={vi.fn()} />);
    await userEvent.click(await screen.findByRole("tab", { name: /Files 2/ }));
    const list = screen.getByRole("list", { name: "Files" });
    expect(within(list).getByText("Project")).toBeTruthy();
    await userEvent.click(within(list).getByText("quotation.pdf"));
    expect(a.openFile).toHaveBeenCalledWith("Acme", "s1", "quotation.md");
    expect(await screen.findByText("Page 1 text")).toBeTruthy();
  });

  it("starts a new session in the project", async () => {
    const onNew = vi.fn();
    render(
      <ProjectPage project={project} actions={actions()} onOpenSession={vi.fn()} onNewSession={onNew} />,
    );
    await userEvent.click(screen.getByRole("button", { name: "New session" }));
    expect(onNew).toHaveBeenCalledWith("Acme");
  });
});
