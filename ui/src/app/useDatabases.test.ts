import { act, renderHook, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { api } from "../lib/api";
import { useDatabases } from "./useDatabases";

vi.mock("../lib/api", () => ({
  api: {
    listDatabases: vi.fn(async () => []),
    databaseProjects: vi.fn(async () => {
      throw new Error("The name cannot be empty.");
    }),
    ownDatabaseCustomizations: vi.fn(async (db: string) => `.databases/${db}`),
    addProjectModuleFolder: vi.fn(async () => ({})),
    importProjectStudio: vi.fn(async () => []),
    installProjectModules: vi.fn(async () => {}),
  },
}));
const mocked = vi.mocked(api);

describe("useDatabases", () => {
  it("still lists the databases when their projects cannot be read", async () => {
    mocked.listDatabases.mockResolvedValueOnce([{ name: "specs_sales" } as never]);
    const { result } = renderHook(() => useDatabases());
    await waitFor(() => expect(result.current.databases).toHaveLength(1));
    expect(result.current.error).toBeNull();
  });

  it("adds a module folder to each selected database and installs it there", async () => {
    const { result } = renderHook(() => useDatabases());
    await act(() => result.current.addCustomization(["a", "b"], "clientModules", "/home/odoo/acme"));
    expect(mocked.addProjectModuleFolder).toHaveBeenCalledWith(".databases/a", "/home/odoo/acme");
    expect(mocked.addProjectModuleFolder).toHaveBeenCalledWith(".databases/b", "/home/odoo/acme");
    expect(mocked.installProjectModules).toHaveBeenCalledWith(".databases/b");
    expect(mocked.importProjectStudio).not.toHaveBeenCalled();
  });
});
