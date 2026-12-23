import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { Databases } from "../app/useDatabases";
import type { DatabaseInfo } from "../lib/types";
import DatabasesPage from "./DatabasesPage";

const db = (over: Partial<DatabaseInfo>): DatabaseInfo => ({
  name: "specs_db_x",
  label: "X",
  version: "19.0",
  modules: [],
  demoData: true,
  enterprise: false,
  auto: false,
  extraAddons: [],
  createdAt: 0,
  lastUsed: Date.now(),
  sizeBytes: 420 * 1024 ** 2,
  running: false,
  ...over,
});

const SALES = db({
  name: "specs_db_sales",
  label: "Sales demo",
  modules: ["sale_management", "crm"],
  running: true,
});
const AUTO = db({ name: "specs_19_0_stock_demo", label: "Auto 19.0: stock", modules: ["stock"], auto: true });

const fakeDbs = () => ({
  databases: [AUTO, SALES],
  busy: {},
  creating: false,
  error: null,
  dismissError: vi.fn(),
  formFor: vi.fn(),
});

function setup(
  over: Partial<Databases> = {},
  usage: Record<string, number> = {},
  versions?: string[],
  onCustomize?: (database: string) => void,
  onAddCustomization?: (databases: string[], kind: "clientModules" | "studio") => void,
) {
  const dbs = {
    databases: [AUTO, SALES],
    owners: {},
    busy: {},
    creating: false,
    error: null,
    dismissError: vi.fn(),
    reload: vi.fn(),
    create: vi.fn(),
    open: vi.fn(),
    start: vi.fn(),
    stop: vi.fn(),
    rename: vi.fn(),
    duplicate: vi.fn(),
    reset: vi.fn(),
    remove: vi.fn(),
    // Enterprise is set up for 19.0 only; names count per version.
    formFor: vi.fn(async (version: string) => ({
      suggestedLabel: `db-${version.replace(".0", "")}-3`,
      enterpriseAvailable: version === "19.0",
    })),
    ...over,
  } as unknown as Databases;
  render(
    <DatabasesPage
      dbs={dbs}
      usage={usage}
      versions={versions}
      defaultVersion={versions?.[0] ?? "19.0"}
      onCustomize={onCustomize}
      onAddCustomization={onAddCustomization}
    />,
  );
  return dbs;
}

describe("DatabasesPage", () => {
  it("lists every database in one list, with their details", () => {
    setup({}, { specs_db_sales: 2 });
    const row = screen.getByRole("row", { name: "Sales demo" });
    expect(row).toHaveTextContent("19.0 Community");
    expect(row).toHaveTextContent("Sales, CRM");
    expect(row).toHaveTextContent(/Running.*used today.*2/);
    expect(screen.getByRole("row", { name: "Auto 19.0: stock" })).toHaveTextContent("Stopped");
  });

  it("bounds a large collection and searches like Odoo: facets per field, all must match", async () => {
    const many = Array.from({ length: 65 }, (_, i) =>
      db({
        name: `db_${i}`,
        label: `Client ${String(i).padStart(2, "0")}`,
        lastUsed: 100 - i,
        version: i % 2 ? "18.0" : "19.0",
        running: i === 64,
        modules: i === 64 ? ["crm"] : [],
      }),
    );
    setup({ databases: many });
    expect(screen.getAllByRole("row")).toHaveLength(21); // with the header row
    await userEvent.click(screen.getByRole("button", { name: "Next" }));
    expect(screen.getByRole("row", { name: "Client 20" })).toBeInTheDocument();

    const search = screen.getByRole("combobox", { name: "Search databases" });
    await userEvent.type(search, "crm");
    expect(screen.getByRole("option", { name: "Search Name for: crm" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("option", { name: "Search Apps for: crm" }));
    // Enter picks the highlighted field; arrows move it.
    await userEvent.type(search, "19{ArrowDown}{ArrowDown}{Enter}");
    expect(screen.getByRole("button", { name: "Remove Version filter" })).toBeInTheDocument();
    expect(screen.getAllByRole("row")).toHaveLength(2);
    expect(screen.getByRole("row", { name: "Client 64" })).toBeInTheDocument();

    // A second text on the same field widens it; another field narrows.
    await userEvent.type(search, "stopped{ArrowUp}{Enter}");
    expect(screen.getByText("No matching databases.")).toBeInTheDocument();
    await userEvent.type(search, "{Backspace}");
    expect(screen.getAllByRole("row")).toHaveLength(2);
    await userEvent.click(screen.getByRole("button", { name: "Remove Apps filter" }));
    await userEvent.click(screen.getByRole("button", { name: "Remove Version filter" }));
    expect(screen.getAllByRole("row")).toHaveLength(21);
    expect(screen.getByRole("row", { name: "Client 00" })).toBeInTheDocument();
  });

  it("sorts by a column header, like Odoo", async () => {
    setup();
    const names = () =>
      screen
        .getAllByRole("row")
        .slice(1)
        .map((r) => r.getAttribute("aria-label"));
    await userEvent.click(screen.getByRole("button", { name: "Name" }));
    expect(names()).toEqual(["Auto 19.0: stock", "Sales demo"]);
    await userEvent.click(screen.getByRole("button", { name: "Name" }));
    expect(names()).toEqual(["Sales demo", "Auto 19.0: stock"]);
  });

  it("starts, opens and stops a database from its row menu", async () => {
    const dbs = setup();
    const menu = async (row: string, item: string) => {
      await userEvent.click(screen.getByRole("button", { name: `More actions for ${row}` }));
      await userEvent.click(screen.getByRole("menuitem", { name: item }));
    };
    await menu("Sales demo", "Open in browser");
    expect(dbs.open).toHaveBeenCalledWith(SALES);
    await menu("Sales demo", "Stop");
    expect(dbs.stop).toHaveBeenCalledWith(SALES);
    await menu("Auto 19.0: stock", "Start");
    expect(dbs.start).toHaveBeenCalledWith(AUTO);
  });

  it("suggests the next numbered name and creates with the chosen edition, apps and demo data", async () => {
    const dbs = setup();
    await userEvent.click(screen.getByRole("button", { name: "New database" }));
    const dialog = screen.getByRole("dialog", { name: "New database" });
    const name = within(dialog).getByLabelText("Name");
    expect(await within(dialog).findByDisplayValue("db-19-3")).toBe(name);
    // Enterprise by default where it is set up.
    expect(within(dialog).getByRole("radio", { name: "Enterprise" })).toHaveAttribute("aria-checked", "true");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Community" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Inventory" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Purchase" }));
    await userEvent.click(within(dialog).getAllByRole("radio", { name: "Off" })[0]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Create" }));
    expect(dbs.create).toHaveBeenCalledWith({
      label: "db-19-3",
      version: "19.0",
      modules: ["stock", "purchase"],
      demoData: false,
      enterprise: false,
    });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("follows the version: its next name, and no Enterprise where it is not set up", async () => {
    setup();
    await userEvent.click(screen.getByRole("button", { name: "New database" }));
    const dialog = screen.getByRole("dialog", { name: "New database" });
    await within(dialog).findByDisplayValue("db-19-3");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Odoo version" }));
    await userEvent.click(within(dialog).getByRole("option", { name: "18.0" }));
    expect(await within(dialog).findByDisplayValue("db-18-3")).toBeInTheDocument();
    const enterprise = within(dialog).getByRole("radio", { name: "Enterprise" });
    expect(enterprise).toBeDisabled();
    expect(within(dialog).getByRole("radio", { name: "Community" })).toHaveAttribute("aria-checked", "true");
    expect(dialog).toHaveTextContent("Enterprise is not set up for Odoo 18.0");
  });

  it("keeps a name the user typed when the version changes", async () => {
    const dbs = setup();
    await userEvent.click(screen.getByRole("button", { name: "New database" }));
    const dialog = screen.getByRole("dialog", { name: "New database" });
    const name = await within(dialog).findByDisplayValue("db-19-3");
    await userEvent.clear(name);
    await userEvent.type(name, "Sales demo");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Odoo version" }));
    await userEvent.click(within(dialog).getByRole("option", { name: "17.0" }));
    await within(dialog).findByText(/not set up for Odoo 17.0/);
    expect(name).toHaveValue("Sales demo");
    await userEvent.click(within(dialog).getByRole("button", { name: "Create" }));
    expect(dbs.create).toHaveBeenCalledWith(
      expect.objectContaining({ label: "Sales demo", version: "17.0" }),
    );
  });

  it("says creating takes a while, and shows what a busy database is doing", () => {
    setup({ creating: true, busy: { specs_db_sales: "copying" } });
    expect(screen.getByRole("status")).toHaveTextContent(/few minutes/);
    const row = screen.getByRole("row", { name: "Sales demo" });
    expect(row).toHaveTextContent("Copying…");
    expect(within(row).getByRole("button", { name: "More actions for Sales demo" })).toBeDisabled();
  });

  it("gives client modules to databases outside projects; project ones show their project", async () => {
    const onCustomize = vi.fn();
    setup({ owners: { specs_19_0_stock_demo: "Acme" } }, {}, undefined, onCustomize);
    const sales = screen.getByRole("row", { name: "Sales demo" });
    await userEvent.click(within(sales).getByRole("button", { name: "More actions for Sales demo" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Client modules and Studio…" }));
    expect(onCustomize).toHaveBeenCalledWith("specs_db_sales");

    const owned = screen.getByRole("row", { name: "Auto 19.0: stock" });
    expect(within(owned).getByText("Acme")).toBeTruthy();
    await userEvent.click(within(owned).getByRole("button", { name: /More actions/ }));
    expect(screen.queryByRole("menuitem", { name: "Client modules and Studio…" })).toBeNull();
  });

  it("acts on the selected databases; customizations only outside projects", async () => {
    const onAdd = vi.fn();
    const dbs = setup({ owners: { specs_19_0_stock_demo: "Acme" } }, {}, undefined, undefined, onAdd);
    await userEvent.click(screen.getByRole("checkbox", { name: "Select Sales demo" }));
    const bar = screen.getByRole("toolbar", { name: "Selected databases" });
    expect(bar).toHaveTextContent("1 selected");
    expect(within(bar).getByRole("button", { name: "Add client modules" })).toBeInTheDocument();
    await userEvent.click(within(bar).getByRole("button", { name: "Start" }));
    expect(dbs.start).toHaveBeenCalledWith(SALES);
    await userEvent.click(screen.getByRole("checkbox", { name: "Select all databases" }));
    expect(bar).toHaveTextContent("2 selected");
    // A project database is in the selection: its modules come from the project.
    expect(within(bar).queryByRole("button", { name: "Add client modules" })).toBeNull();
    await userEvent.click(within(bar).getByRole("button", { name: "Delete" }));
    expect(screen.getByRole("dialog", { name: "Delete databases?" })).toHaveTextContent("2 databases");
    await userEvent.click(
      within(screen.getByRole("dialog", { name: "Delete databases?" })).getByRole("button", {
        name: "Delete",
      }),
    );
    expect(dbs.remove).toHaveBeenCalledTimes(2);
    expect(onAdd).not.toHaveBeenCalled();
  });

  it("adds client modules or a Studio export to the selected databases outside projects", async () => {
    const onAdd = vi.fn();
    render(
      <DatabasesPage dbs={{ ...fakeDbs(), owners: {} } as never} usage={{}} onAddCustomization={onAdd} />,
    );
    await userEvent.click(screen.getByRole("checkbox", { name: "Select Sales demo" }));
    const bar = screen.getByRole("toolbar", { name: "Selected databases" });
    await userEvent.click(within(bar).getByRole("button", { name: "Add client modules" }));
    expect(onAdd).toHaveBeenCalledWith(["specs_db_sales"], "clientModules");
    await userEvent.click(screen.getByRole("checkbox", { name: "Select all databases" }));
    await userEvent.click(within(bar).getByRole("button", { name: "Add Studio export" }));
    expect(onAdd).toHaveBeenLastCalledWith(["specs_db_sales", "specs_19_0_stock_demo"], "studio");
  });

  it("renames and duplicates from the row menu", async () => {
    const dbs = setup();
    const row = screen.getByRole("row", { name: "Sales demo" });
    await userEvent.click(within(row).getByRole("button", { name: "More actions for Sales demo" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Rename" }));
    const name = within(screen.getByRole("dialog", { name: "Rename database" })).getByLabelText("Name");
    await userEvent.clear(name);
    await userEvent.type(name, "Sales v2{Enter}");
    expect(dbs.rename).toHaveBeenCalledWith(SALES, "Sales v2");

    await userEvent.click(within(row).getByRole("button", { name: "More actions for Sales demo" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Duplicate" }));
    const copy = within(screen.getByRole("dialog", { name: "Duplicate database" })).getByLabelText("Name");
    expect(copy).toHaveValue("Sales demo (copy)");
    await userEvent.click(screen.getByRole("button", { name: "Duplicate" }));
    expect(dbs.duplicate).toHaveBeenCalledWith(SALES, "Sales demo (copy)");
  });

  it("resets and deletes, telling how many sessions use it", async () => {
    const dbs = setup({}, { specs_db_sales: 3 });
    const row = screen.getByRole("row", { name: "Sales demo" });
    await userEvent.click(within(row).getByRole("button", { name: /More actions/ }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Reset to fresh" }));
    expect(dbs.reset).not.toHaveBeenCalled();
    const reset = screen.getByRole("dialog", { name: "Reset database?" });
    await userEvent.click(within(reset).getByRole("button", { name: "Reset" }));
    expect(dbs.reset).toHaveBeenCalledWith(SALES);
    await userEvent.click(within(row).getByRole("button", { name: /More actions/ }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Delete" }));
    const confirm = screen.getByRole("dialog", { name: "Delete database?" });
    expect(confirm).toHaveTextContent("3 sessions use it");
    await userEvent.click(within(confirm).getByRole("button", { name: "Cancel" }));
    expect(dbs.remove).not.toHaveBeenCalled();
  });

  it("invites to create a first database", () => {
    setup({ databases: [] });
    expect(screen.getByText("No databases yet.")).toBeInTheDocument();
  });

  it("offers only the Odoo versions on this computer, 19.0 or not", async () => {
    setup({}, {}, ["18.0", "17.0"]);
    await userEvent.click(screen.getByRole("button", { name: "New database" }));
    const dialog = screen.getByRole("dialog", { name: "New database" });
    const select = within(dialog).getByRole("combobox", { name: "Odoo version" });
    expect(select).toHaveTextContent("18.0");
    await userEvent.click(select);
    expect(
      within(dialog)
        .getAllByRole("option")
        .map((o) => o.textContent),
    ).toEqual(["18.0", "17.0"]);
  });
});
