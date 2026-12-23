import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { SkillInfo } from "../lib/bindings/SkillInfo";
import SkillsPage, { type SkillActions } from "./SkillsPage";

const BUILT_IN: SkillInfo = {
  id: "impact-check",
  name: "Impact check",
  description: "Before changing existing behaviour.",
  builtIn: true,
  updatedAt: 0,
};

function actions(): SkillActions & { skills: SkillInfo[]; bodies: Record<string, string> } {
  const a = {
    skills: [BUILT_IN],
    bodies: { "impact-check": "# Impact check\n\nSearch first." } as Record<string, string>,
    list: vi.fn(async () => a.skills),
    read: vi.fn(async (id: string) => ({ info: a.skills.find((s) => s.id === id)!, body: a.bodies[id] })),
    save: vi.fn(async (id: string | null, d: { name: string; description: string; body: string }) => {
      const newId = d.name.toLowerCase().replace(/[^a-z0-9]+/g, "-");
      const info = {
        id: newId,
        name: d.name,
        description: d.description,
        builtIn: false,
        updatedAt: Date.now(),
      };
      a.skills = [...a.skills.filter((s) => s.id !== id), info];
      a.bodies[newId] = d.body;
      return info;
    }),
    remove: vi.fn(async (id: string) => {
      a.skills = a.skills.filter((s) => s.id !== id);
    }),
    duplicate: vi.fn(async (id: string) => {
      const from = a.skills.find((s) => s.id === id)!;
      const info = { ...from, id: `${id}-copy`, name: `${from.name} copy`, builtIn: false };
      a.skills = [...a.skills, info];
      a.bodies[info.id] = a.bodies[id];
      return info;
    }),
    importFrom: vi.fn(async () => {
      const info = {
        id: "pricing",
        name: "Pricing",
        description: "Price lists.",
        builtIn: false,
        updatedAt: 1,
      };
      a.skills = [...a.skills, info];
      return info;
    }),
    exportTo: vi.fn(async () => {}),
    writeWithAi: vi.fn(async () => ({
      name: "Returns",
      description: "Customer returns.",
      body: "1. Check the route.",
    })),
    pickFile: vi.fn(async () => "/home/u/pricing.md"),
    pickFolder: vi.fn(async () => "/home/u/skill"),
    pickSavePath: vi.fn(async () => "/home/u/out.md"),
  };
  return a;
}

describe("SkillsPage", () => {
  it("shows a built-in skill read-only, and duplicates it into an editable one", async () => {
    const a = actions();
    render(<SkillsPage actions={a} />);
    await userEvent.click(await screen.findByRole("button", { name: "Impact check" }));
    expect(await screen.findByText("Search first.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Name" })).toHaveAttribute("readonly");
    expect(screen.queryByRole("button", { name: "Save" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: /Duplicate to my skills/ }));
    expect(a.duplicate).toHaveBeenCalledWith("impact-check");
    expect(await screen.findByRole("button", { name: "Save" })).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Name" })).toHaveValue("Impact check copy");
  });

  it("writes a new skill and lists it as the person's own", async () => {
    const a = actions();
    render(<SkillsPage actions={a} />);
    await userEvent.click(await screen.findByRole("button", { name: "New skill" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Name" }), "Valuation check");
    expect(screen.getByText("/valuation-check")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "When to use it" }), "Stock valuation.");
    await userEvent.type(screen.getByRole("textbox", { name: "Instructions" }), "Compare totals.");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(a.save).toHaveBeenCalledWith(null, {
      name: "Valuation check",
      description: "Stock valuation.",
      body: "Compare totals.",
    });
    await userEvent.click(await screen.findByRole("button", { name: "Skills" }));
    const row = await screen.findByRole("row", { name: "Valuation check" });
    expect(row).toHaveTextContent("Mine");
  });

  it("has the AI write a draft that is only saved when the person saves it", async () => {
    const a = actions();
    render(<SkillsPage actions={a} />);
    await userEvent.click(await screen.findByRole("button", { name: /Write with AI/ }));
    const dialog = screen.getByRole("dialog", { name: "Write a skill with AI" });
    await userEvent.type(within(dialog).getByRole("textbox"), "Returns to the right warehouse");
    await userEvent.click(within(dialog).getByRole("button", { name: "Write skill" }));
    expect(a.writeWithAi).toHaveBeenCalledWith("Returns to the right warehouse");
    expect(await screen.findByRole("textbox", { name: "Name" })).toHaveValue("Returns");
    expect(a.save).not.toHaveBeenCalled();
  });

  it("imports a shared skill, exports and deletes own skills but never built-in ones", async () => {
    const a = actions();
    render(<SkillsPage actions={a} />);
    await userEvent.click(await screen.findByRole("button", { name: "Import" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "A skill file (.md)" }));
    expect(a.importFrom).toHaveBeenCalledWith("/home/u/pricing.md");
    expect(await screen.findByText(/Imported Pricing/)).toBeInTheDocument();

    expect(screen.getByRole("checkbox", { name: "Select Impact check" })).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: "More actions for Impact check" }));
    expect(screen.queryByRole("menuitem", { name: "Delete" })).toBeNull();

    await userEvent.click(screen.getByRole("button", { name: "More actions for Pricing" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Export" }));
    expect(a.exportTo).toHaveBeenCalledWith("pricing", "/home/u/out.md");

    await userEvent.click(screen.getByRole("checkbox", { name: "Select Pricing" }));
    await userEvent.click(
      within(screen.getByRole("toolbar", { name: "Selected skills" })).getByRole("button", {
        name: /Delete/,
      }),
    );
    const confirm = screen.getByRole("dialog", { name: "Delete skill?" });
    await userEvent.click(within(confirm).getByRole("button", { name: "Delete" }));
    expect(a.remove).toHaveBeenCalledWith("pricing");
    await waitFor(() => expect(screen.queryByRole("row", { name: "Pricing" })).toBeNull());
  });

  it("finds skills by source like Odoo's search", async () => {
    const a = actions();
    a.skills = [
      ...a.skills,
      { id: "mine", name: "Mine one", description: "x", builtIn: false, updatedAt: 1 },
    ];
    render(<SkillsPage actions={a} />);
    const search = await screen.findByRole("combobox", { name: "Search skills" });
    await userEvent.type(search, "built{ArrowDown}{ArrowDown}{Enter}");
    expect(screen.getAllByRole("row")).toHaveLength(2);
    expect(screen.getByRole("row", { name: "Impact check" })).toBeInTheDocument();
  });
});
