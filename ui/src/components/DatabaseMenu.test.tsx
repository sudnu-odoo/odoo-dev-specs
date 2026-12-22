import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { DatabaseInfo } from "../lib/types";
import DatabaseMenu from "./DatabaseMenu";

const base = {
  version: "19.0",
  demoData: true,
  enterprise: false,
  createdAt: 0,
  lastUsed: 0,
  sizeBytes: 0,
  extraAddons: [],
  running: false,
};
const DBS: DatabaseInfo[] = [
  { ...base, name: "specs_db_sales", label: "Sales demo", modules: ["sale_management"], auto: false },
  { ...base, name: "specs_19_0_stock_demo", label: "Auto 19.0: stock", modules: ["stock"], auto: true },
];

function setup(selected: string | null) {
  const props = { onChange: vi.fn(), onManage: vi.fn() };
  render(<DatabaseMenu databases={DBS} selected={selected} {...props} />);
  return props;
}
const chip = () => screen.getByRole("button", { name: /^Database/ });

describe("DatabaseMenu", () => {
  it("shows No database until one is chosen, then its name, version and state", () => {
    setup(null);
    expect(chip()).toHaveTextContent("No database");
  });

  it("shows the chosen database and lists every database in one list, made by hand or not", async () => {
    const props = setup("specs_19_0_stock_demo");
    expect(chip()).toHaveTextContent("Auto 19.0: stock · 19.0");
    expect(chip()).toHaveTextContent("stopped");
    await userEvent.click(chip());
    const groups = screen.getAllByRole("group").map((g) => g.getAttribute("aria-label"));
    expect(groups).toEqual([null, "Your databases"]);
    expect(screen.getByRole("menuitemradio", { name: "Auto 19.0: stock" })).toHaveAttribute(
      "aria-checked",
      "true",
    );
    await userEvent.click(screen.getByRole("menuitemradio", { name: "Sales demo" }));
    expect(props.onChange).toHaveBeenCalledWith("specs_db_sales");
  });

  it("goes back to No database and opens the Databases page", async () => {
    const props = setup("specs_db_sales");
    await userEvent.click(chip());
    await userEvent.click(screen.getByRole("menuitemradio", { name: "No database" }));
    expect(props.onChange).toHaveBeenCalledWith(null);
    await userEvent.click(chip());
    await userEvent.click(screen.getByRole("menuitem", { name: "Manage databases…" }));
    expect(props.onManage).toHaveBeenCalled();
  });

  it("says when the chosen database was deleted", () => {
    setup("specs_db_gone");
    expect(chip()).toHaveTextContent("Deleted database");
  });

  it("makes a new database for the session and opens the session's one in the browser", async () => {
    const props = { onChange: vi.fn(), onManage: vi.fn(), onCreate: vi.fn(), onOpen: vi.fn() };
    render(<DatabaseMenu databases={DBS} selected="specs_db_sales" {...props} />);
    await userEvent.click(chip());
    await userEvent.click(screen.getByRole("menuitem", { name: "Start and open in browser" }));
    expect(props.onOpen).toHaveBeenCalled();
    await userEvent.click(chip());
    await userEvent.click(screen.getByRole("menuitem", { name: "New database…" }));
    expect(props.onCreate).toHaveBeenCalled();
  });

  it("refuses to delete a database other sessions use", async () => {
    const onDelete = vi.fn();
    render(
      <DatabaseMenu
        databases={DBS}
        selected="specs_db_sales"
        onChange={vi.fn()}
        onManage={vi.fn()}
        onDelete={onDelete}
        usedElsewhere={2}
      />,
    );
    await userEvent.click(chip());
    const del = screen.getByRole("menuitem", { name: /Delete database/ });
    expect(del).toHaveTextContent("2 other sessions use it");
    await userEvent.click(del);
    expect(onDelete).not.toHaveBeenCalled();
  });

  it("shows a database being made", () => {
    render(
      <DatabaseMenu
        databases={DBS}
        selected={null}
        onChange={vi.fn()}
        onManage={vi.fn()}
        onOpen={vi.fn()}
        creating
      />,
    );
    expect(chip()).toHaveTextContent("Creating database…");
    expect(chip()).toBeDisabled();
  });

  it("with many databases: the five most recent, Show all, and a search", async () => {
    const many: DatabaseInfo[] = Array.from({ length: 9 }, (_, i) => ({
      ...base,
      name: `specs_db_${i}`,
      label: `db-19-${i}`,
      modules: i === 3 ? ["crm"] : ["sale_management"],
      auto: false,
      extraAddons: [],
      lastUsed: i,
    }));
    const onChange = vi.fn();
    render(<DatabaseMenu databases={many} selected={null} onChange={onChange} onManage={vi.fn()} />);
    await userEvent.click(chip());
    const names = () => screen.getAllByRole("menuitemradio").map((o) => o.getAttribute("aria-label"));
    expect(names()).toEqual(["No database", "db-19-8", "db-19-7", "db-19-6", "db-19-5", "db-19-4"]);
    await userEvent.click(screen.getByRole("button", { name: "Show all (9)" }));
    expect(names()).toHaveLength(10);
    await userEvent.type(screen.getByRole("textbox", { name: "Search databases" }), "crm{Enter}");
    expect(onChange).toHaveBeenCalledWith("specs_db_3");
    await userEvent.click(chip());
    expect(screen.getByRole("textbox", { name: "Search databases" })).toHaveValue("");
    expect(names()).toHaveLength(6);
  });
});
