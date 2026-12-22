import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import ProjectContextDialog, { type ProjectContextActions } from "./ProjectContextDialog";
import type { ProjectContext } from "../lib/bindings/ProjectContext";
import type { ContextModule } from "../lib/bindings/ContextModule";

function actions(start: ProjectContext): ProjectContextActions & { ctx: ProjectContext } {
  const a = {
    ctx: start,
    load: vi.fn(async () => a.ctx),
    saveInstructions: vi.fn(async (_p: string, text: string) => {
      a.ctx = { ...a.ctx, instructions: text };
    }),
    forgetMemory: vi.fn(async (_p: string, line: string) => {
      a.ctx = {
        ...a.ctx,
        memory: a.ctx.memory
          .split("\n")
          .filter((l) => l !== line)
          .join("\n"),
      };
    }),
    addFile: vi.fn(async () => {
      const f = { name: "notes.md", bytes: 2048 };
      a.ctx = { ...a.ctx, files: [...a.ctx.files, f] };
      return f;
    }),
    removeFile: vi.fn(async (_p: string, name: string) => {
      a.ctx = { ...a.ctx, files: a.ctx.files.filter((f) => f.name !== name) };
    }),
    importStudio: vi.fn(async () => {
      const m: ContextModule = {
        name: "studio_customization",
        source: "studio",
        path: null,
      };
      a.ctx = { ...a.ctx, modules: [...a.ctx.modules.filter((x) => x.source !== "studio"), m] };
      return [m];
    }),
    importModules: vi.fn(async () => {
      const m: ContextModule = { name: "acme_online", source: "module", path: null };
      a.ctx = { ...a.ctx, modules: [...a.ctx.modules, m] };
      return [m];
    }),
    removeModule: vi.fn(async (_p: string, name: string) => {
      a.ctx = { ...a.ctx, modules: a.ctx.modules.filter((m) => m.name !== name) };
    }),
    addModuleFolder: vi.fn(async (_p: string, path: string) => {
      const f = { path, modules: ["telbix_barcode", "telbix_mrp"] };
      a.ctx = { ...a.ctx, moduleFolders: [...a.ctx.moduleFolders, f] };
      return f;
    }),
    removeModuleFolder: vi.fn(async (_p: string, path: string) => {
      a.ctx = { ...a.ctx, moduleFolders: a.ctx.moduleFolders.filter((f) => f.path !== path) };
    }),
    leaveOutModule: vi.fn(async (_p: string, path: string, module: string) => {
      a.ctx = {
        ...a.ctx,
        moduleFolders: a.ctx.moduleFolders.map((f) =>
          f.path === path ? { ...f, modules: f.modules.filter((m) => m !== module) } : f,
        ),
      };
    }),
    installModules: vi.fn(async () => {}),
    pickFile: vi.fn(async () => "/home/u/file.zip"),
    pickFolder: vi.fn(async () => "/home/odoo/project"),
  };
  return a as never;
}

const empty: ProjectContext = {
  description: "",
  instructions: "",
  memory: "",
  databases: [],
  moduleFolders: [],
  files: [],
  modules: [],
};

const embedded = (a: ProjectContextActions) =>
  render(<ProjectContextDialog project="Acme" actions={a} onClose={vi.fn()} embedded />);

describe("ProjectContextDialog", () => {
  it("writes the instructions in a window", async () => {
    const a = actions(empty);
    embedded(a);
    await userEvent.click(await screen.findByRole("button", { name: "View instructions" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Instructions" }), "Sells furniture");
    await userEvent.click(screen.getByRole("button", { name: "Save instructions" }));
    expect(a.saveInstructions).toHaveBeenCalledWith("Acme", "Sells furniture");
    expect(await screen.findByRole("button", { name: "View instructions" })).toBeTruthy();
  });

  it("adds and removes a file through its management view", async () => {
    const a = actions(empty);
    embedded(a);
    await userEvent.click(await screen.findByRole("button", { name: "View files" }));
    expect(a.pickFile).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Add files" }));
    expect(screen.getAllByText("2 KB")).not.toHaveLength(0);
    await userEvent.click(screen.getByRole("button", { name: "Remove notes.md" }));
    await waitFor(() => expect(screen.queryByText("notes.md")).toBeNull());
  });

  it("opens a file in its own app and shows a picture's preview", async () => {
    const a = actions({
      ...empty,
      files: [
        { name: "plan.pdf", bytes: 10 },
        { name: "notes.md", bytes: 5 },
      ],
    });
    a.launchFile = vi.fn(async () => {});
    a.filePreview = vi.fn(async (_p: string, name: string) =>
      name.endsWith(".pdf") ? "data:image/png;base64,AA" : null,
    );
    embedded(a);
    await userEvent.click(await screen.findByRole("button", { name: "View files" }));
    await userEvent.click(screen.getByRole("radio", { name: "Blocks" }));
    await waitFor(() => expect(document.querySelectorAll(".file-card img")).toHaveLength(1));
    await userEvent.click(screen.getByRole("button", { name: /^plan\.pdf/ }));
    expect(a.launchFile).toHaveBeenCalledWith("Acme", "plan.pdf");
  });

  it("shows the memory read-only, a line at a time can be forgotten", async () => {
    const a = actions({ ...empty, memory: "- They say offer for quotation.\n- One warehouse." });
    embedded(a);
    expect(await screen.findByText("2 notes")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "View memory" }));
    expect(screen.queryByRole("textbox")).toBeNull();
    const list = screen.getByRole("list", { name: "Memory" });
    expect(within(list).getByText("One warehouse.")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Forget One warehouse." }));
    expect(a.forgetMemory).toHaveBeenCalledWith("Acme", "- One warehouse.");
    await waitFor(() => expect(screen.queryByText("One warehouse.")).toBeNull());
  });

  it("imports a Studio export, then replaces it", async () => {
    const a = actions(empty);
    embedded(a);
    await userEvent.click(await screen.findByRole("button", { name: "View studio import" }));
    expect(a.pickFile).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Import Studio export" }));
    expect(a.importStudio).toHaveBeenCalledWith("Acme", "/home/u/file.zip");
    expect(await screen.findAllByText("studio_customization")).toHaveLength(2);

    await userEvent.click(screen.getByRole("button", { name: "Replace export" }));
    expect(a.importStudio).toHaveBeenCalledTimes(2);
  });

  it("links a folder: its path heads its modules, each can be left out", async () => {
    const a = actions(empty);
    embedded(a);
    await userEvent.click(await screen.findByRole("button", { name: "View custom modules" }));
    await userEvent.click(screen.getByRole("button", { name: "Add folder" }));
    expect(a.addModuleFolder).toHaveBeenCalledWith("Acme", "/home/odoo/project");
    const group = await screen.findByRole("region", { name: "/home/odoo/project" });
    expect(within(group).getByText("telbix_barcode")).toBeTruthy();
    await userEvent.click(within(group).getByRole("button", { name: "Remove telbix_mrp" }));
    expect(a.leaveOutModule).toHaveBeenCalledWith("Acme", "/home/odoo/project", "telbix_mrp");
    await waitFor(() => expect(screen.queryByText("telbix_mrp")).toBeNull());
    expect(within(screen.getByRole("list", { name: "Project context" })).getByText("1 module")).toBeTruthy();
    await userEvent.click(within(group).getByRole("button", { name: "Remove /home/odoo/project" }));
    expect(a.removeModuleFolder).toHaveBeenCalledWith("Acme", "/home/odoo/project");
  });

  it("installs the modules into the project's databases right away", async () => {
    const a = actions({ ...empty, databases: ["specs_acme"] });
    embedded(a);
    await userEvent.click(await screen.findByRole("button", { name: "View custom modules" }));
    await userEvent.click(screen.getByRole("button", { name: "Add folder" }));
    await waitFor(() => expect(a.installModules).toHaveBeenCalledWith("Acme"));
  });

  it("asks to install even when the project has no database (none is made for it)", async () => {
    const a = actions(empty);
    embedded(a);
    await userEvent.click(await screen.findByRole("button", { name: "View studio import" }));
    expect(a.pickFile).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Import Studio export" }));
    await screen.findAllByText("studio_customization");
    await waitFor(() => expect(a.installModules).toHaveBeenCalledWith("Acme"));
  });

  it("shows an error from the app", async () => {
    const a = actions(empty);
    a.addModuleFolder = vi.fn(async () => {
      throw "No Odoo module there";
    });
    embedded(a);
    await userEvent.click(await screen.findByRole("button", { name: "View custom modules" }));
    await userEvent.click(screen.getByRole("button", { name: "Add folder" }));
    expect((await screen.findByRole("alert")).textContent).toContain("No Odoo module there");
  });
});
