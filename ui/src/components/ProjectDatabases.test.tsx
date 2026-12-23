import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import ProjectDatabases, { type ProjectDatabaseActions } from "./ProjectDatabases";
import type { ProjectDatabase } from "../lib/bindings/ProjectDatabase";

const db = (name: string, label: string, more: Partial<ProjectDatabase> = {}): ProjectDatabase => ({
  name,
  label,
  version: "17.0",
  enterprise: true,
  isDefault: false,
  clientModules: true,
  studio: true,
  running: false,
  lastUsed: 0,
  chats: 0,
  moduleStates: [],
  studioState: null,
  sizeBytes: 0,
  customLines: 0,
  ...more,
});

const setup = db("specs_setup", "Acme client setup", {
  isDefault: true,
  chats: 4,
  moduleStates: [
    { name: "acme_sale", state: { kind: "upToDate" } },
    { name: "acme_stock", state: { kind: "upToDate" } },
  ],
});
const test = db("specs_test", "Acme test", {
  moduleStates: [
    { name: "acme_sale", state: { kind: "upToDate" } },
    { name: "acme_report", state: { kind: "notInstalled" } },
    {
      name: "acme_invoice",
      state: { kind: "cantInstall", reason: { kind: "missingDependency", module: "partner_firstname" } },
    },
    { name: "acme_legacy", state: { kind: "removedFromFolder" } },
  ],
});
const standard = db("specs_standard", "Acme standard", { clientModules: false, studio: false });

function actions(): ProjectDatabaseActions {
  return {
    projectDatabases: vi.fn(async () => [setup, test, standard]),
    databaseForm: vi.fn(async () => ({ suggestedLabel: "db-17-1", enterpriseAvailable: true }) as never),
    createProjectDatabase: vi.fn(async () => "specs_new"),
    setDefaultDatabase: vi.fn(async () => {}),
    installCustomization: vi.fn(async () => {}),
    clientModulesVersion: vi.fn(async () => ({ kind: "one" as const, versions: "17.0" })),
    openDatabase: vi.fn(async () => {}),
    startDatabase: vi.fn(async () => {}),
    stopDatabase: vi.fn(async () => {}),
    deleteDatabase: vi.fn(async () => {}),
    pickFolder: vi.fn(async () => "/clients/acme"),
    pickFile: vi.fn(async () => "/clients/acme/studio.zip"),
    addModuleFolder: vi.fn(async () => ({}) as never),
    importStudio: vi.fn(async () => ({}) as never),
  };
}

const show = (a: ProjectDatabaseActions, onChanged = vi.fn()) =>
  render(
    <ProjectDatabases
      project="Acme"
      actions={a}
      clientModules={5}
      hasStudio
      defaultVersion="19.0"
      onChanged={onChanged}
      onClose={vi.fn()}
    />,
  );

describe("ProjectDatabases", () => {
  it("lists each database with what its client modules need", async () => {
    show(actions());
    const row = (label: string) => screen.getByRole("button", { name: label }).closest("tr")!;
    await screen.findByText("Acme client setup");
    expect(within(row("Acme client setup")).getByText("2 of 2 up to date")).toBeTruthy();
    expect(within(row("Acme test")).getByText("1 of 3 · 1 can't install")).toBeTruthy();
    expect(within(row("Acme standard")).getAllByText("—").length).toBeGreaterThan(0);
  });

  it("installs the client modules on the selected databases at once", async () => {
    const a = actions();
    show(a);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Select Acme test" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Select Acme standard" }));
    await userEvent.click(screen.getByRole("button", { name: "Add custom module" }));
    await waitFor(() =>
      expect(a.installCustomization).toHaveBeenCalledWith(
        "Acme",
        ["specs_test", "specs_standard"],
        "clientModules",
      ),
    );
    expect(a.addModuleFolder).toHaveBeenCalledWith("Acme", "/clients/acme");
  });

  it("selects every database from the header", async () => {
    show(actions());
    await userEvent.click(await screen.findByRole("checkbox", { name: "Select all databases" }));
    expect(screen.getByRole("button", { name: "Clear selection" }).textContent).toContain("3 selected");
    expect(screen.getByRole("toolbar", { name: "Selected databases" })).toBeTruthy();
  });

  it("tags the default database and makes another one the default for new sessions", async () => {
    const a = actions();
    show(a);
    const row = (await screen.findByRole("button", { name: "Acme client setup" })).closest("tr")!;
    expect(within(row).getByText("Default")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "More actions for Acme test" }));
    await userEvent.click(screen.getByRole("menuitem", { name: /Set as default/ }));
    expect(a.setDefaultDatabase).toHaveBeenCalledWith("Acme", "specs_test");
  });

  it("starts a stopped database and stops a running one from its row menu", async () => {
    const a = actions();
    a.projectDatabases = vi.fn(async () => [setup, { ...test, running: true }]);
    show(a);
    await userEvent.click(await screen.findByRole("button", { name: "More actions for Acme client setup" }));
    await userEvent.click(screen.getByRole("menuitem", { name: /Start/ }));
    await waitFor(() => expect(a.startDatabase).toHaveBeenCalledWith("specs_setup"));
    await userEvent.click(screen.getByRole("button", { name: "More actions for Acme test" }));
    await userEvent.click(screen.getByRole("menuitem", { name: /Stop/ }));
    await waitFor(() => expect(a.stopDatabase).toHaveBeenCalledWith("specs_test"));
  });

  it("deletes the selected databases only after confirming", async () => {
    const a = actions();
    show(a);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Select Acme test" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Select Acme standard" }));
    await userEvent.click(screen.getByRole("button", { name: "Delete" }));
    let confirm = await screen.findByRole("alertdialog", { name: "Delete databases?" });
    await userEvent.click(within(confirm).getByRole("button", { name: "Cancel" }));
    expect(a.deleteDatabase).not.toHaveBeenCalled();

    await userEvent.click(screen.getByRole("button", { name: "Delete" }));
    confirm = await screen.findByRole("alertdialog", { name: "Delete databases?" });
    await userEvent.click(within(confirm).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(a.deleteDatabase).toHaveBeenCalledTimes(2));
    expect(a.deleteDatabase).toHaveBeenCalledWith("Acme", "specs_test");
    expect(a.deleteDatabase).toHaveBeenCalledWith("Acme", "specs_standard");
  });

  it("makes a database with the client's setup, in the client modules' version", async () => {
    const a = actions();
    const changed = vi.fn();
    show(a, changed);
    await userEvent.click(await screen.findByRole("button", { name: "New database" }));
    const dialog = await screen.findByRole("dialog");
    await waitFor(() => expect(within(dialog).getByRole("textbox")).toHaveValue("Acme client setup"));
    expect(within(dialog).getByRole("combobox", { name: "Odoo version" })).toHaveTextContent("17.0");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: /Studio customizations/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Create" }));
    await waitFor(() =>
      expect(a.createProjectDatabase).toHaveBeenCalledWith(
        "Acme",
        expect.objectContaining({
          label: "Acme client setup",
          version: "17.0",
          clientModules: true,
          studio: false,
        }),
      ),
    );
    expect(changed).toHaveBeenCalled();
  });

  it("shows every module's state and why one cannot be installed", async () => {
    show(actions());
    await userEvent.click(await screen.findByRole("button", { name: "Acme test" }));
    const modules = screen.getByRole("list", { name: "Custom modules" });
    expect(within(modules).getByText("Not installed")).toBeTruthy();
    expect(within(modules).getByText("Can't install")).toBeTruthy();
    expect(within(modules).getByText(/Needs “partner_firstname”/)).toBeTruthy();
    expect(within(modules).getByText("Removed from folder")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Acme test" })).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Databases" }));
    expect(screen.getByRole("table")).toBeTruthy();
  });

  it("installs the client modules on a standard database from its page", async () => {
    const a = actions();
    show(a);
    await userEvent.click(await screen.findByRole("button", { name: "Acme standard" }));
    expect(screen.getByText("Not installed on this database.")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Install custom modules" }));
    expect(a.installCustomization).toHaveBeenCalledWith("Acme", ["specs_standard"], "clientModules");
  });
});
