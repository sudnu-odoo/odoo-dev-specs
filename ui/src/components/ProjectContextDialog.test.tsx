import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import ProjectContextDialog, { type ProjectContextActions } from "./ProjectContextDialog";
import type { ProjectContext } from "../lib/bindings/ProjectContext";

function actions(start: ProjectContext): ProjectContextActions & { ctx: ProjectContext } {
  const a = {
    ctx: start,
    load: vi.fn(async () => a.ctx),
    saveInstructions: vi.fn(async (_p: string, text: string) => {
      a.ctx = { ...a.ctx, instructions: text };
    }),
    addFile: vi.fn(async () => {
      const f = { name: "notes.md", bytes: 2048 };
      a.ctx = { ...a.ctx, files: [...a.ctx.files, f] };
      return f;
    }),
    removeFile: vi.fn(async (_p: string, name: string) => {
      a.ctx = { ...a.ctx, files: a.ctx.files.filter((f) => f.name !== name) };
    }),
    importModules: vi.fn(async () => {
      const m = { name: "studio_customization", source: "studio" as const, removedRecords: 3 };
      a.ctx = { ...a.ctx, modules: [m] };
      return [m];
    }),
    removeModule: vi.fn(async () => {
      a.ctx = { ...a.ctx, modules: [] };
    }),
    pickFile: vi.fn(async () => "/home/u/file"),
    pickFolder: vi.fn(async () => "/home/u/repo"),
  };
  return a as never;
}

const empty: ProjectContext = { instructions: "", files: [], modules: [] };

describe("ProjectContextDialog", () => {
  it("saves the instructions", async () => {
    const a = actions(empty);
    render(<ProjectContextDialog project="Acme" actions={a} onClose={vi.fn()} />);
    const box = await screen.findByRole("textbox", { name: "Instructions" });
    await userEvent.type(box, "Sells furniture");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(a.saveInstructions).toHaveBeenCalledWith("Acme", "Sells furniture");
    expect(await screen.findByText("Saved")).toBeTruthy();
  });

  it("adds and removes a file", async () => {
    const a = actions(empty);
    render(<ProjectContextDialog project="Acme" actions={a} onClose={vi.fn()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Add file" }));
    expect(await screen.findByText("notes.md")).toBeTruthy();
    expect(screen.getByText("2 KB")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Remove notes.md" }));
    await waitFor(() => expect(screen.queryByText("notes.md")).toBeNull());
  });

  it("imports a Studio export and says what was left out", async () => {
    const a = actions(empty);
    render(<ProjectContextDialog project="Acme" actions={a} onClose={vi.fn()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Import Studio export (.zip)" }));
    expect(a.importModules).toHaveBeenCalledWith("Acme", "/home/u/file");
    expect(await screen.findByText("studio_customization")).toBeTruthy();
    expect(screen.getByText("Studio")).toBeTruthy();
    expect(screen.getByRole("status").textContent).toContain("3 customer records left out");
  });

  it("imports a folder of modules", async () => {
    const a = actions(empty);
    render(<ProjectContextDialog project="Acme" actions={a} onClose={vi.fn()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Add module folder" }));
    expect(a.importModules).toHaveBeenCalledWith("Acme", "/home/u/repo");
  });

  it("shows an error from the app", async () => {
    const a = actions(empty);
    a.importModules = vi.fn(async () => {
      throw "No Odoo module there";
    });
    render(<ProjectContextDialog project="Acme" actions={a} onClose={vi.fn()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Add module folder" }));
    expect((await screen.findByRole("alert")).textContent).toContain("No Odoo module there");
  });
});
