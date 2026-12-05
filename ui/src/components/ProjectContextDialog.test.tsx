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
    saveMemory: vi.fn(async (_p: string, text: string) => {
      a.ctx = { ...a.ctx, memory: text };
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
        removedRecords: 3,
        path: null,
      };
      a.ctx = { ...a.ctx, modules: [...a.ctx.modules.filter((x) => x.source !== "studio"), m] };
      return [m];
    }),
    importModules: vi.fn(async () => {
      const m: ContextModule = {
        name: "acme_sale",
        source: "module",
        removedRecords: 0,
        path: "/home/u/repo/acme_sale",
      };
      a.ctx = { ...a.ctx, modules: [...a.ctx.modules, m] };
      return [m];
    }),
    removeModule: vi.fn(async (_p: string, name: string) => {
      a.ctx = { ...a.ctx, modules: a.ctx.modules.filter((m) => m.name !== name) };
    }),
    listDatabases: vi.fn(async () => [
      { name: "specs_acme", label: "Acme test", version: "19.0", auto: false },
      { name: "specs_auto", label: "Auto", version: "19.0", auto: true },
    ]),
    setDatabase: vi.fn(async (_p: string, database: string | null) => {
      a.ctx = { ...a.ctx, database };
    }),
    openDatabase: vi.fn(async () => {}),
    pickFile: vi.fn(async () => "/home/u/file"),
    pickFolder: vi.fn(async () => "/home/u/repo"),
  };
  return a as never;
}

const empty: ProjectContext = { instructions: "", memory: "", database: null, files: [], modules: [] };

const embedded = (a: ProjectContextActions) =>
  render(<ProjectContextDialog project="Acme" actions={a} onClose={vi.fn()} embedded />);

describe("ProjectContextDialog", () => {
  it("lists each part as a row with its action, and no explanations", async () => {
    embedded(actions(empty));
    const rows = await screen.findByRole("list", { name: "Project context" });
    expect(
      within(rows)
        .getAllByRole("listitem")
        .map((r) => r.textContent),
    ).toEqual([
      "InstructionsAdd",
      "FilesAdd",
      "MemoryView",
      "StudioImport",
      "Custom modulesAdd",
      "DatabaseChoose",
    ]);
  });

  it("writes the instructions in a window", async () => {
    const a = actions(empty);
    embedded(a);
    await userEvent.click(await screen.findByRole("button", { name: "Add instructions" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Instructions" }), "Sells furniture");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(a.saveInstructions).toHaveBeenCalledWith("Acme", "Sells furniture");
    expect(await screen.findByRole("button", { name: "Edit instructions" })).toBeTruthy();
  });

  it("adds a file straight away and removes it from the list", async () => {
    const a = actions(empty);
    embedded(a);
    await userEvent.click(await screen.findByRole("button", { name: "Add files" }));
    expect(await screen.findByText("1 file")).toBeTruthy();
    await userEvent.click(screen.getByText("Files"));
    expect(screen.getByText("2 KB")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Remove notes.md" }));
    await waitFor(() => expect(screen.queryByText("notes.md")).toBeNull());
  });

  it("shows and edits the memory the assistant keeps", async () => {
    const a = actions({ ...empty, memory: "- They say offer for quotation.\n- One warehouse." });
    embedded(a);
    expect(await screen.findByText("2 notes")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "View memory" }));
    const box = screen.getByRole("textbox", { name: "Memory" }) as HTMLTextAreaElement;
    expect(box.value).toContain("One warehouse");
    await userEvent.clear(box);
    await userEvent.type(box, "- Two warehouses.");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(a.saveMemory).toHaveBeenCalledWith("Acme", "- Two warehouses.");
  });

  it("imports a Studio export, then replaces it", async () => {
    const a = actions(empty);
    embedded(a);
    await userEvent.click(await screen.findByRole("button", { name: "Import studio" }));
    expect(a.importStudio).toHaveBeenCalledWith("Acme", "/home/u/file");
    expect(await screen.findByText("studio_customization")).toBeTruthy();
    expect(screen.getByRole("status").textContent).toContain("3 customer records left out");
    await userEvent.click(screen.getByRole("button", { name: "Replace studio" }));
    expect(a.importStudio).toHaveBeenCalledTimes(2);
  });

  it("adds custom modules, shows where each came from, and removes one", async () => {
    const a = actions(empty);
    embedded(a);
    await userEvent.click(await screen.findByRole("button", { name: "Add custom modules" }));
    expect(a.importModules).toHaveBeenCalledWith("Acme", "/home/u/repo");
    expect(await screen.findByText("1 module")).toBeTruthy();
    await userEvent.click(screen.getByText("Custom modules"));
    expect(screen.getByText("/home/u/repo/acme_sale")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Remove acme_sale" }));
    expect(a.removeModule).toHaveBeenCalledWith("Acme", "acme_sale");
  });

  it("chooses the project's database among the ones people made, then opens it", async () => {
    const a = actions(empty);
    embedded(a);
    await userEvent.click(await screen.findByRole("button", { name: "Choose database" }));
    const select = await screen.findByRole("combobox", { name: "Database" });
    await screen.findByRole("option", { name: "Acme test · 19.0" });
    expect(screen.queryByRole("option", { name: /Auto/ })).toBeNull();
    await userEvent.selectOptions(select, "specs_acme");
    expect(a.setDatabase).toHaveBeenCalledWith("Acme", "specs_acme");
    await userEvent.click(await screen.findByRole("button", { name: "Open" }));
    expect(a.openDatabase).toHaveBeenCalledWith("specs_acme");
    await userEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(await screen.findByText("Acme test")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Open database" }));
    expect(a.openDatabase).toHaveBeenCalledTimes(2);
  });

  it("shows an error from the app", async () => {
    const a = actions(empty);
    a.importModules = vi.fn(async () => {
      throw "No Odoo module there";
    });
    embedded(a);
    await userEvent.click(await screen.findByRole("button", { name: "Add custom modules" }));
    expect((await screen.findByRole("alert")).textContent).toContain("No Odoo module there");
  });
});
