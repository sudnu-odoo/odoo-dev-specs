import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import ProjectDatabases, { type ProjectDatabaseActions } from "./ProjectDatabases";
import type { DatabaseInfo } from "../lib/types";

const db = (name: string, label: string, more: Partial<DatabaseInfo> = {}): DatabaseInfo => ({
  name,
  label,
  version: "19.0",
  modules: [],
  demoData: true,
  enterprise: false,
  auto: false,
  extraAddons: [],
  createdAt: 0,
  lastUsed: 0,
  sizeBytes: 0,
  running: false,
  ...more,
});

function actions(): ProjectDatabaseActions {
  return {
    listDatabases: vi.fn(async () => [
      db("specs_acme", "Acme test", { running: true }),
      db("specs_other", "Other client"),
      db("specs_auto", "Auto 19.0", { auto: true }),
    ]),
    databaseForm: vi.fn(async () => ({ label: "db-19-3", editions: [] }) as never),
    createDatabase: vi.fn(async () => db("specs_new", "New one")),
    linkDatabase: vi.fn(async () => {}),
    unlinkDatabase: vi.fn(async () => {}),
    openDatabase: vi.fn(async () => {}),
    stopDatabase: vi.fn(async () => {}),
    installModules: vi.fn(async () => {}),
  };
}

const show = (a: ProjectDatabaseActions, linked: string[], onChanged = vi.fn()) =>
  render(
    <ProjectDatabases
      project="Acme"
      linked={linked}
      actions={a}
      defaultVersion="19.0"
      onChanged={onChanged}
    />,
  );

describe("ProjectDatabases", () => {
  it("lists the project's databases, opens and stops one", async () => {
    const a = actions();
    show(a, ["specs_acme"]);
    expect(await screen.findByText("Acme test")).toBeTruthy();
    expect(screen.getByText("19.0 · running")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Open" }));
    expect(a.openDatabase).toHaveBeenCalledWith("specs_acme");
    await userEvent.click(screen.getByRole("button", { name: "Stop" }));
    expect(a.stopDatabase).toHaveBeenCalledWith("specs_acme");
  });

  it("adds one of the people's databases and installs the project's modules", async () => {
    const a = actions();
    const changed = vi.fn();
    show(a, ["specs_acme"], changed);
    const select = await screen.findByRole("combobox", { name: "Add a database" });
    await screen.findByRole("option", { name: "Other client · 19.0" });
    expect(screen.queryByRole("option", { name: /Auto/ })).toBeNull();
    await userEvent.selectOptions(select, "specs_other");
    expect(a.linkDatabase).toHaveBeenCalledWith("Acme", "specs_other");
    await waitFor(() => expect(a.installModules).toHaveBeenCalledWith("Acme"));
    expect(changed).toHaveBeenCalled();
  });

  it("removes a database from the project without deleting it", async () => {
    const a = actions();
    show(a, ["specs_acme"]);
    await userEvent.click(await screen.findByRole("button", { name: "Remove Acme test from the project" }));
    expect(a.unlinkDatabase).toHaveBeenCalledWith("Acme", "specs_acme");
  });
});
