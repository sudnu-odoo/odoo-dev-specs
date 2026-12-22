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

  it("bounds a large collection and combines search, version and status filters", async () => {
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
    await userEvent.type(screen.getByRole("searchbox", { name: "Search databases" }), "crm");
    await userEvent.selectOptions(screen.getByLabelText("Filter by Odoo version"), "19.0");
    await userEvent.selectOptions(screen.getByLabelText("Filter by status"), "running");
    expect(screen.getAllByRole("row")).toHaveLength(2);
    expect(screen.getByRole("row", { name: "Client 64" })).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText("Filter by Odoo version"), "18.0");
    expect(screen.getByText("No matching databases.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Clear filters" }));
    expect(screen.getAllByRole("row")).toHaveLength(21); // with the header row
    expect(screen.getByRole("row", { name: "Client 00" })).toBeInTheDocument();
  });

  it("opens a database in the browser and stops a running one", async () => {
    const dbs = setup();
    const row = screen.getByRole("row", { name: "Sales demo" });
    await userEvent.click(within(row).getByRole("button", { name: "Open" }));
    expect(dbs.open).toHaveBeenCalledWith(SALES);
    await userEvent.click(within(row).getByRole("button", { name: "Stop" }));
    expect(dbs.stop).toHaveBeenCalledWith(SALES);
    const stopped = screen.getByRole("row", { name: "Auto 19.0: stock" });
    expect(within(stopped).queryByRole("button", { name: "Stop" })).not.toBeInTheDocument();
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
    await userEvent.selectOptions(within(dialog).getByLabelText("Odoo version"), "18.0");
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
    await userEvent.selectOptions(within(dialog).getByLabelText("Odoo version"), "17.0");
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
    expect(within(row).getByRole("button", { name: "Open" })).toBeDisabled();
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
    expect(within(owned).getByRole("checkbox")).toBeDisabled();
    await userEvent.click(within(owned).getByRole("button", { name: /More actions/ }));
    expect(screen.queryByRole("menuitem", { name: "Client modules and Studio…" })).toBeNull();
  });

  it("adds client modules or a Studio export to the selected databases outside projects", async () => {
    const onAdd = vi.fn();
    render(
      <DatabasesPage dbs={{ ...fakeDbs(), owners: {} } as never} usage={{}} onAddCustomization={onAdd} />,
    );
    await userEvent.click(screen.getByRole("checkbox", { name: "Select Sales demo" }));
    const bar = screen.getByRole("toolbar", { name: "Selected databases" });
    expect(bar).toHaveTextContent("1 selected");
    await userEvent.click(within(bar).getByRole("button", { name: "Add client modules" }));
    expect(onAdd).toHaveBeenCalledWith(["specs_db_sales"], "clientModules");
    await userEvent.click(screen.getByRole("checkbox", { name: "Select all databases outside projects" }));
    await userEvent.click(within(bar).getByRole("button", { name: "Add Studio export" }));
    expect(onAdd).toHaveBeenLastCalledWith(["specs_19_0_stock_demo", "specs_db_sales"], "studio");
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
    expect(dbs.reset).toHaveBeenCalledWith(SALES);
    await userEvent.click(within(row).getByRole("button", { name: /More actions/ }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Delete" }));
    expect(dbs.remove).toHaveBeenCalledWith(SALES, 3);
  });

  it("invites to create a first database", () => {
    setup({ databases: [] });
    expect(screen.getByText("No databases yet.")).toBeInTheDocument();
  });

  it("offers only the Odoo versions on this computer, 19.0 or not", async () => {
    setup({}, {}, ["18.0", "17.0"]);
    await userEvent.click(screen.getByRole("button", { name: "New database" }));
    const dialog = screen.getByRole("dialog", { name: "New database" });
    const select = within(dialog).getByLabelText("Odoo version");
    expect(
      within(select)
        .getAllByRole("option")
        .map((o) => o.textContent),
    ).toEqual(["18.0", "17.0"]);
    expect(select).toHaveValue("18.0");
  });
});
