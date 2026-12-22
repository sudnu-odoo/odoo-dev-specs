import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import DatabaseCustomizations, { type DatabaseCustomizationsActions } from "./DatabaseCustomizations";
import type { ProjectContext } from "../lib/bindings/ProjectContext";
import type { ProjectDatabase } from "../lib/bindings/ProjectDatabase";

const OWNER = ".databases/specs_sales";

function actions() {
  let ctx: ProjectContext = {
    instructions: "",
    memory: "",
    databases: ["specs_sales"],
    files: [],
    modules: [],
    moduleFolders: [],
  } as never;
  let states: ProjectDatabase["moduleStates"] = [];
  const a = {
    ownCustomizations: vi.fn(async () => OWNER),
    load: vi.fn(async () => ctx),
    addModuleFolder: vi.fn(async (_o: string, path: string) => {
      const f = { path, modules: ["acme_sale"] };
      ctx = { ...ctx, moduleFolders: [f] };
      return f;
    }),
    installModules: vi.fn(async () => {
      states = [{ name: "acme_sale", state: { kind: "upToDate" } }];
    }),
    projectDatabases: vi.fn(
      async (): Promise<ProjectDatabase[]> => [
        {
          name: "specs_sales",
          label: "Sales demo",
          version: "19.0",
          enterprise: false,
          isDefault: false,
          clientModules: true,
          studio: true,
          running: false,
          lastUsed: 0,
          chats: 1,
          moduleStates: states,
          studioState: null,
          sizeBytes: 0,
          customLines: 0,
        },
      ],
    ),
    installCustomization: vi.fn(async () => {}),
    openDatabase: vi.fn(async () => {}),
    pickFolder: vi.fn(async () => "/home/odoo/acme"),
    pickFile: vi.fn(async () => null),
  };
  return a as typeof a & DatabaseCustomizationsActions;
}

describe("DatabaseCustomizations", () => {
  it("adds client modules to a database outside projects and installs them on it", async () => {
    const a = actions();
    render(<DatabaseCustomizations database="specs_sales" actions={a} onClose={() => {}} />);

    expect(await screen.findByRole("button", { name: "View custom modules" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "View instructions" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "View custom modules" }));
    await userEvent.click(screen.getByRole("button", { name: "Add folder" }));

    expect(a.addModuleFolder).toHaveBeenCalledWith(OWNER, "/home/odoo/acme");
    await waitFor(() => expect(a.installModules).toHaveBeenCalledWith(OWNER));
    await userEvent.click(screen.getAllByRole("button", { name: "Close" })[0]);
    const states = await screen.findByRole("list", { name: "Custom modules" });
    expect(within(states).getByText("acme_sale")).toBeTruthy();
  });
});
