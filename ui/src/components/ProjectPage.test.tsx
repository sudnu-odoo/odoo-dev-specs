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
      description: "Odoo 19 rollout for Acme",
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
        sizeBytes: 0,
        customLines: 0,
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
    loadScene: vi.fn(async () => "{}"),
    openDrawing: vi.fn(async () => {}),
    renameProject: vi.fn(async () => {}),
    setDescription: vi.fn(async () => {}),
  } as unknown as ProjectPageActions;
}

function show(a = actions(), extra: Partial<Parameters<typeof ProjectPage>[0]> = {}) {
  const props = {
    project,
    actions: a,
    onOpenSession: vi.fn(),
    onStartSession: vi.fn(),
    onDeleteProject: vi.fn(),
    onRenamed: vi.fn(),
    ...extra,
  };
  return { props, ...render(<ProjectPage {...props} />) };
}

describe("ProjectPage", () => {
  it("lists the sessions, newest first, and opens one", async () => {
    const { props } = show();
    const rows = within(screen.getByRole("list", { name: "Sessions" })).getAllByRole("button");
    expect(rows.map((r) => r.textContent)).toEqual([
      expect.stringContaining("Credit hold"),
      expect.stringContaining("Approvals"),
    ]);
    await userEvent.click(rows[1]);
    expect(props.onOpenSession).toHaveBeenCalledWith({ project: "Acme", sessionId: "s1" });
  });

  it("starts a new session with the first message on Enter", async () => {
    const { props } = show();
    await userEvent.type(screen.getByRole("textbox", { name: "New session" }), "Map the approvals{Enter}");
    expect(props.onStartSession).toHaveBeenCalledWith("Acme", "Map the approvals");
  });

  it("shows the description and saves edited details", async () => {
    const a = actions();
    const { props } = show(a);
    expect(await screen.findByText("Odoo 19 rollout for Acme")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "More actions for Acme" }));
    await userEvent.click(screen.getByRole("menuitem", { name: /Edit details/ }));
    const dialog = screen.getByRole("dialog");
    const name = within(dialog).getByRole("textbox", { name: "Name" });
    await userEvent.clear(name);
    await userEvent.type(name, "Acme Corp");
    await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    expect(a.renameProject).toHaveBeenCalledWith("Acme", "Acme Corp");
    expect(props.onRenamed).toHaveBeenCalledWith("Acme Corp");
  });

  it("opens a drawing from Artifacts in its own window", async () => {
    const a = actions();
    show(a);
    await userEvent.click(await screen.findByRole("button", { name: "View artifacts" }));
    await userEvent.click(screen.getByText("thumb Approvals"));
    expect(a.openDrawing).toHaveBeenCalledWith({ project: "Acme", sessionId: "s1" }, "Approvals");
  });

  it("shows the project's databases in a pop-up", async () => {
    show();
    await userEvent.click(await screen.findByRole("button", { name: "View databases" }));
    expect(await within(screen.getByRole("dialog")).findByText("Acme test")).toBeTruthy();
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
    const { props, rerender } = show(a);
    rerender(<ProjectPage {...props} project={{ ...project, name: "Other client" }} />);
    const artifacts = await screen.findByRole("button", { name: "View artifacts" });
    await screen.findByText("Odoo 19 rollout for Acme");
    await act(async () => resolveOld({ drawings: [], files: [] }));
    expect(artifacts.textContent).toContain("1");
  });

  it("shows a load failure and lets the user retry", async () => {
    const a = actions();
    vi.mocked(a.overview).mockRejectedValueOnce(new Error("Disk unavailable"));
    show(a);
    expect(await screen.findByRole("alert")).toHaveTextContent("Disk unavailable");
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    await screen.findByText("Odoo 19 rollout for Acme");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });
});
