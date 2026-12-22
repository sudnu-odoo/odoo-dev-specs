import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import Sidebar, { type SidebarProps } from "./Sidebar";
import type { ProjectInfo } from "../lib/types";

const session = (id: string, title: string) => ({
  id,
  title,
  provider: "claude" as const,
  created_at: 0,
  conversation_id: null,
  access: "auto" as const,
  database: null,
  hosting: null,
  version: null,
  updated_at: 0,
  started: false,
});

const projects: ProjectInfo[] = [
  {
    name: "Acme",
    sessions: [
      { ...session("s1", "Delivery window"), hosting: "online", version: "saas-19.2" },
      session("s2", "Invoice layout"),
    ],
  },
  { name: "Globex", sessions: [] },
];
const withLoose: ProjectInfo[] = [{ name: "", sessions: [session("s3", "Quick question")] }, ...projects];

function setup(overrides: Partial<SidebarProps> = {}) {
  const props: SidebarProps = {
    projects,
    selected: { project: "Acme", sessionId: "s1" },
    onSelect: vi.fn(),
    onNewSession: vi.fn(),
    onSearch: vi.fn(),
    onCreateSession: vi.fn(),
    onDeleteSession: vi.fn(),
    onDeleteProject: vi.fn(),
    onOpenProjectContext: vi.fn(),
    onOpenProject: vi.fn(),
    onNewProject: vi.fn(),
    onMoveSession: vi.fn(),
    onPinSession: vi.fn(),
    onPinProject: vi.fn(),
    onRenameSession: vi.fn().mockResolvedValue(undefined),
    onOpenSettings: vi.fn(),
    ...overrides,
  };
  render(<Sidebar {...props} />);
  return props;
}

/** Pick an action from a row's ⋯ menu. */
async function rowAction(row: string, action: string | RegExp) {
  await userEvent.click(screen.getAllByRole("button", { name: `More actions for ${row}` })[0]);
  await userEvent.click(screen.getByRole("menuitem", { name: action }));
}

describe("Sidebar", () => {
  it("shows each session's client hosting and version, and a spinner while it works", () => {
    setup({ running: ["s2"] });
    expect(screen.getByRole("button", { name: "Delivery window" })).toHaveAttribute(
      "title",
      expect.stringContaining("Online · 19.2"),
    );
    const invoice = screen.getByRole("button", { name: "Invoice layout" }).parentElement!;
    expect(within(invoice).getByRole("status", { name: "Working" })).toBeInTheDocument();
  });

  it("reorders projects and sessions without moving sessions between projects", () => {
    const props = setup({ onReorderProject: vi.fn(), onReorderSession: vi.fn() });
    const transfer = { setData: vi.fn(), effectAllowed: "", dropEffect: "" };
    const acme = screen.getByRole("button", { name: "Acme" }).closest(".tree-project")!;
    const globex = screen.getByRole("button", { name: "Globex" }).closest(".tree-project")!;
    fireEvent.dragStart(globex.querySelector(".tree-project-header")!, { dataTransfer: transfer });
    fireEvent.dragOver(acme, { dataTransfer: transfer });
    fireEvent.drop(acme, { dataTransfer: transfer });
    expect(props.onReorderProject).toHaveBeenCalledWith("Globex", "Acme", false);
    const source = screen.getByRole("button", { name: "Invoice layout" }).closest(".tree-session")!;
    const target = screen.getByRole("button", { name: "Delivery window" }).closest(".tree-session")!;
    fireEvent.dragStart(source, { dataTransfer: transfer });
    fireEvent.dragOver(target, { dataTransfer: transfer });
    fireEvent.drop(target, { dataTransfer: transfer });
    expect(props.onReorderSession).toHaveBeenCalledWith("s2", "s1", false);
    expect(props.onMoveSession).not.toHaveBeenCalled();
  });

  it("opens a project's page when its name is clicked", async () => {
    const props = setup();
    await userEvent.click(screen.getByRole("button", { name: "Acme" }));
    expect(props.onOpenProject).toHaveBeenCalledWith("Acme");
  });

  it("folds and unfolds an open project's sessions by its name, like Claude Desktop", async () => {
    const props = setup({ projectOpen: "Acme" });
    const name = screen.getByRole("button", { name: "Acme" });
    await userEvent.click(name);
    expect(name).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("button", { name: "Delivery window" })).not.toBeInTheDocument();
    await userEvent.click(name);
    expect(screen.getByRole("button", { name: "Delivery window" })).toBeInTheDocument();
    expect(props.onOpenProject).not.toHaveBeenCalled();
  });

  it("shows or hides a project's sessions with its folder", async () => {
    setup();
    const acme = screen.getByRole("button", { name: "Hide sessions of Acme" });
    expect(acme).toHaveAttribute("aria-expanded", "true");
    await userEvent.click(acme);
    expect(acme).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("button", { name: "Delivery window" })).not.toBeInTheDocument();
    // Still possible to start a session in a closed project.
    expect(screen.getByRole("button", { name: "More actions for Acme" })).toBeInTheDocument();
    await userEvent.click(acme);
    expect(screen.getByRole("button", { name: "Delivery window" })).toBeInTheDocument();
  });

  it("lists projects with their sessions and marks the open one", () => {
    setup();
    expect(screen.getByText("Acme")).toBeInTheDocument();
    expect(screen.getByText("Globex")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Delivery window" })).toHaveAttribute("aria-current", "true");
    expect(screen.getByRole("button", { name: "Invoice layout" })).not.toHaveAttribute("aria-current");
  });

  it("opens a session on click", async () => {
    const props = setup();
    await userEvent.click(screen.getByRole("button", { name: "Invoice layout" }));
    expect(props.onSelect).toHaveBeenCalledWith({ project: "Acme", sessionId: "s2" });
  });

  it("asks for a new session and for the search, with their shortcuts shown", async () => {
    const props = setup();
    await userEvent.click(screen.getByRole("button", { name: "New session Ctrl N" }));
    expect(props.onNewSession).toHaveBeenCalled();
    const search = screen.getByRole("button", { name: "Search Ctrl K" });
    expect(search).toHaveTextContent("Ctrl K");
    await userEvent.click(search);
    expect(props.onSearch).toHaveBeenCalled();
  });

  it("starts a new session in a project", async () => {
    const props = setup();
    await rowAction("Globex", "New session");
    expect(props.onCreateSession).toHaveBeenCalledWith("Globex");
  });

  it("renames a session from its rename button", async () => {
    const props = setup();
    await rowAction("Invoice layout", "Rename");
    const field = screen.getByRole("textbox", { name: "Session name" });
    expect(field).toHaveValue("Invoice layout");
    await userEvent.clear(field);
    await userEvent.type(field, "Invoice v2{Enter}");
    expect(props.onRenameSession).toHaveBeenCalledWith({ project: "Acme", sessionId: "s2" }, "Invoice v2");
    expect(props.onRenameSession).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("textbox", { name: "Session name" })).not.toBeInTheDocument();
  });

  it("renames on double-click and cancels with Escape", async () => {
    const props = setup();
    await userEvent.dblClick(screen.getByRole("button", { name: "Delivery window" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Session name" }), " X{Escape}");
    expect(props.onRenameSession).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Delivery window" })).toBeInTheDocument();
  });

  it("does not rename to an unchanged or blank title", async () => {
    const props = setup();
    await rowAction("Invoice layout", "Rename");
    await userEvent.type(screen.getByRole("textbox", { name: "Session name" }), "{Enter}");
    await rowAction("Delivery window", "Rename");
    await userEvent.clear(screen.getByRole("textbox", { name: "Session name" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Session name" }), "   {Enter}");
    expect(props.onRenameSession).not.toHaveBeenCalled();
  });

  it("deletes a session", async () => {
    const props = setup();
    await rowAction("Invoice layout", "Delete");
    expect(props.onDeleteSession).toHaveBeenCalledWith({ project: "Acme", sessionId: "s2" });
    expect(props.onSelect).not.toHaveBeenCalled();
  });

  it("deletes a project from its header", async () => {
    const props = setup();
    await rowAction("Globex", "Delete project");
    expect(props.onDeleteProject).toHaveBeenCalledWith("Globex");
  });

  it("opens a project's context from its header", async () => {
    const props = setup();
    await rowAction("Globex", "Project context");
    expect(props.onOpenProjectContext).toHaveBeenCalledWith("Globex");
  });

  it("guides the user when there are no sessions yet", () => {
    setup({ projects: [], selected: null });
    expect(screen.getByText(/Start with New session/)).toBeInTheDocument();
  });

  it("lists sessions without a project under Sessions, apart from the projects", () => {
    setup({ projects: withLoose });
    const quick = screen.getByRole("button", { name: "Quick question" });
    expect(quick.closest(".tree-loose")).not.toBeNull();
    expect(screen.queryByRole("button", { name: "" })).not.toBeInTheDocument();
  });

  it("asks for a new project", async () => {
    const props = setup();
    await userEvent.click(screen.getByRole("button", { name: "New project" }));
    expect(props.onNewProject).toHaveBeenCalled();
  });

  it("drags a session into a project", () => {
    const props = setup({ projects: withLoose });
    const row = screen.getByRole("button", { name: "Quick question" }).parentElement!;
    const globex = screen.getByRole("button", { name: "Globex" }).closest(".tree-project")!;
    const dataTransfer = { setData: vi.fn(), effectAllowed: "", dropEffect: "" };
    fireEvent.dragStart(row, { dataTransfer });
    fireEvent.dragOver(globex, { dataTransfer });
    expect(globex).toHaveAttribute("data-drop", "true");
    fireEvent.drop(globex, { dataTransfer });
    expect(props.onMoveSession).toHaveBeenCalledWith({ project: "", sessionId: "s3" }, "Globex");
  });

  it("drags a session out of its project, and not into the one it is in", () => {
    const props = setup({ projects: withLoose });
    const row = screen.getByRole("button", { name: "Invoice layout" }).parentElement!;
    const acme = screen.getByRole("button", { name: "Acme" }).closest(".tree-project")!;
    const dataTransfer = { setData: vi.fn(), effectAllowed: "", dropEffect: "" };
    fireEvent.dragStart(row, { dataTransfer });
    fireEvent.drop(acme, { dataTransfer });
    expect(props.onMoveSession).not.toHaveBeenCalled();
    fireEvent.dragStart(row, { dataTransfer });
    fireEvent.drop(document.querySelector(".tree-loose")!, { dataTransfer });
    expect(props.onMoveSession).toHaveBeenCalledWith({ project: "Acme", sessionId: "s2" }, "");
  });

  it("lists five sessions per project, with Show more for the rest, and the open one always", async () => {
    const many = Array.from({ length: 8 }, (_, i) => session(`m${i}`, `Spec ${i}`));
    setup({ projects: [{ name: "Big", sessions: many }], selected: { project: "Big", sessionId: "m7" } });
    expect(screen.getByRole("button", { name: "Spec 4" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Spec 5" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Spec 7" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Show 2 more" }));
    expect(screen.getByRole("button", { name: "Spec 5" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Show less" }));
    expect(screen.queryByRole("button", { name: "Spec 5" })).not.toBeInTheDocument();
  });

  it("unfolds a closed project when it is picked in the search", async () => {
    const props: SidebarProps = {
      projects,
      selected: null,
      onSelect: vi.fn(),
      onNewSession: vi.fn(),
      onSearch: vi.fn(),
      onNewProject: vi.fn(),
      onCreateSession: vi.fn(),
      onDeleteSession: vi.fn(),
      onDeleteProject: vi.fn(),
      onOpenProjectContext: vi.fn(),
      onOpenProject: vi.fn(),
      onMoveSession: vi.fn(),
      onPinSession: vi.fn(),
      onPinProject: vi.fn(),
      onRenameSession: vi.fn(),
      onOpenSettings: vi.fn(),
    };
    const { rerender } = render(<Sidebar {...props} />);
    await userEvent.click(screen.getByRole("button", { name: "Hide sessions of Acme" }));
    expect(screen.queryByRole("button", { name: "Invoice layout" })).not.toBeInTheDocument();
    rerender(<Sidebar {...props} reveal={{ project: "Acme", at: 1 }} />);
    expect(await screen.findByRole("button", { name: "Invoice layout" })).toBeInTheDocument();
  });

  it("pins a session or a project, and lists what is pinned on top", async () => {
    const props = setup();
    await rowAction("Invoice layout", "Pin to the top");
    expect(props.onPinSession).toHaveBeenCalledWith({ project: "Acme", sessionId: "s2" }, true);
    await rowAction("Globex", "Pin to the top");
    expect(props.onPinProject).toHaveBeenCalledWith("Globex", true);
  });

  it("shows pinned projects and sessions in Pinned, and unpins them there", async () => {
    const pinned: ProjectInfo[] = [
      {
        name: "Acme",
        sessions: [session("s1", "Delivery window"), { ...session("s2", "Invoice layout"), pinned: true }],
      },
      { name: "Globex", pinned: true, sessions: [session("g1", "Lots")] },
    ];
    const props = setup({ projects: pinned });
    const group = screen.getByRole("group", { name: "Pinned" });
    expect(within(group).getByRole("button", { name: "Globex" })).toBeInTheDocument();
    expect(within(group).getByRole("button", { name: "Invoice layout" }).parentElement).toHaveTextContent(
      "Acme",
    );
    // Pinned projects and sessions are listed only in Pinned.
    expect(screen.getAllByRole("button", { name: "Globex" })).toHaveLength(1);
    expect(screen.getAllByRole("button", { name: "Invoice layout" })).toHaveLength(1);
    await userEvent.click(within(group).getByRole("button", { name: "More actions for Globex" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Unpin" }));
    expect(props.onPinProject).toHaveBeenCalledWith("Globex", false);
  });

  it("folds a section from its title, and remembers it", async () => {
    setup();
    await userEvent.click(screen.getByRole("button", { name: "Projects" }));
    expect(screen.queryByRole("button", { name: "Acme" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Projects" })).toHaveAttribute("aria-expanded", "false");
    await userEvent.click(screen.getByRole("button", { name: "Projects" }));
    expect(screen.getByRole("button", { name: "Acme" })).toBeInTheDocument();
  });

  it("draws a row's menu over the whole window, so nothing in the list covers it", async () => {
    setup();
    await userEvent.click(screen.getByRole("button", { name: "More actions for Acme" }));
    const menu = screen.getByRole("menu", { name: "Acme" });
    expect(menu.parentElement).toBe(document.body);
    expect(menu).toHaveStyle({ position: "fixed" });
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
  });
});
