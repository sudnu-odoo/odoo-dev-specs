import { act, render, screen, within } from "@testing-library/react";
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
    load: vi.fn(async () => ({
      instructions: "",
      memory: "",
      databases: ["specs_acme"],
      moduleFolders: [],
      files: [],
      modules: [],
    })),
    projectDatabases: vi.fn(async () => [
      {
        name: "specs_acme",
        label: "Acme test",
        version: "19.0",
        enterprise: false,
        isDefault: true,
        clientModules: true,
        studio: true,
        running: false,
        lastUsed: 0,
        chats: 1,
        moduleStates: [],
        studioState: null,
      },
    ]),
    clientModulesVersion: vi.fn(async () => ({ kind: "unknown" as const })),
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
    const rows = within(screen.getByRole("list", { name: "Chats" })).getAllByRole("button");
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
    await userEvent.click(screen.getByRole("button", { name: "New chat" }));
    expect(onNew).toHaveBeenCalledWith("Acme");
  });
});

describe("ProjectPage databases", () => {
  it("has a Databases tab next to Drawings with the project's databases", async () => {
    render(
      <ProjectPage project={project} actions={actions()} onOpenSession={vi.fn()} onNewSession={vi.fn()} />,
    );
    const tabs = screen.getAllByRole("tab").map((t) => t.textContent?.replace(/\d+/, "").trim());
    expect(tabs).toEqual(["Chats", "Drawings", "Databases", "Files"]);
    await userEvent.click(await screen.findByRole("tab", { name: /Databases 1/ }));
    expect(await screen.findByText("Acme test")).toBeTruthy();
  });
});

describe("Project loading regressions", () => {
  it("discards the previous project's response after navigation", async () => {
    const a = actions();
    let resolveOld!: (value: Awaited<ReturnType<ProjectPageActions["overview"]>>) => void;
    vi.mocked(a.overview).mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveOld = resolve;
        }),
    );
    const props = { actions: a, onOpenSession: vi.fn(), onNewSession: vi.fn() };
    const { rerender } = render(<ProjectPage {...props} project={project} />);
    rerender(<ProjectPage {...props} project={{ ...project, name: "Other client" }} />);
    await userEvent.click(await screen.findByRole("tab", { name: /Files 2/ }));
    await act(async () => resolveOld({ drawings: [], files: [] }));
    expect(screen.getByRole("tab", { name: /Files 2/ })).toBeInTheDocument();
    expect(screen.getByText("kickoff.md")).toBeInTheDocument();
  });

  it("keeps a cancelled file viewer closed when reading finishes", async () => {
    const a = actions();
    let resolveFile!: (value: Awaited<ReturnType<ProjectPageActions["openFile"]>>) => void;
    vi.mocked(a.openFile).mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveFile = resolve;
        }),
    );
    render(<ProjectPage project={project} actions={a} onOpenSession={vi.fn()} onNewSession={vi.fn()} />);
    await userEvent.click(await screen.findByRole("tab", { name: /Files 2/ }));
    await userEvent.click(screen.getByText("quotation.pdf"));
    await userEvent.click(screen.getByRole("button", { name: "Close" }));
    await act(async () => resolveFile({ text: "Late file", image: null }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("shows a load failure and lets the user retry", async () => {
    const a = actions();
    vi.mocked(a.overview).mockRejectedValueOnce(new Error("Disk unavailable"));
    render(<ProjectPage project={project} actions={a} onOpenSession={vi.fn()} onNewSession={vi.fn()} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("Disk unavailable");
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByRole("tab", { name: /Files 2/ })).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });
});
