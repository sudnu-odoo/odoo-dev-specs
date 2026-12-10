import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../lib/api";
import VersionsPageView from "./VersionsPage";
import { useOdooDownloads } from "../app/useOdooDownloads";

const refreshDownloads = () => {};
function VersionsPage() {
  const downloads = useOdooDownloads(refreshDownloads);
  return <VersionsPageView sourceDownloads={downloads} />;
}

vi.mock("../lib/api", () => ({
  api: {
    odooVersions: vi.fn(),
    odooPublishedVersions: vi.fn(),
    onSetupProgress: vi.fn(async (handler: Progress) => {
      progress = handler;
      return () => {};
    }),
    updateOdooVersion: vi.fn(),
    removeOdooVersion: vi.fn(),
    downloadOdoo: vi.fn(async () => {}),
    useOdooFolder: vi.fn(),
    githubStatus: vi.fn(async () => ({ installed: true, connected: false, enterprise: false })),
    githubConnect: vi.fn(),
  },
}));
vi.mock("../lib/confirm", () => ({ confirmAction: vi.fn(async () => true) }));
const folders: (string | null)[] = [];
vi.mock("../lib/pickFolder", () => ({ pickFolder: vi.fn(async () => folders.shift() ?? null) }));
type Progress = (u: {
  key: string;
  task: { state: string; progress: number | null; message: string };
}) => void;
let progress: Progress = () => {};
const mocked = vi.mocked(api);
const ready = { state: "ready", linked: false } as const;

beforeEach(() => {
  vi.clearAllMocks();
  mocked.githubStatus.mockResolvedValue({
    installed: true,
    connected: false,
    enterprise: false,
    unreachable: false,
  });
  mocked.odooVersions.mockResolvedValue({
    downloadsFolder: "/home/me/odoo-versions",
    downloaded: [
      {
        version: "saas-19.2",
        community: ready,
        enterprise: ready,
        updated: Date.now(),
        sizeBytes: 2.8 * 1024 ** 3,
        communityPath: "/home/me/odoo-versions/saas-19.2/odoo",
        enterprisePath: "/home/me/odoo-versions/saas-19.2/enterprise",
        pythonReady: true,
      },
      {
        version: "19.0",
        community: { state: "ready", linked: true },
        enterprise: { state: "missing" },
        updated: 0,
        sizeBytes: 1024 ** 2,
        communityPath: "/home/me/odev/worktrees/19.0/odoo",
        enterprisePath: null,
        pythonReady: true,
      },
    ],
  });
  mocked.odooPublishedVersions.mockResolvedValue({
    available: ["saas-19.2", "19.0", "18.0"],
    latestSaas: "saas-19.2",
  });
});

/** Pick a version in the app's own list (a system dropdown is cut off at the window edge). */
async function choose(version: string, expected?: string[]) {
  await userEvent.click(await screen.findByRole("button", { name: /^Version to add/ }));
  const list = screen.getByRole("listbox", { name: "Versions Odoo publishes" });
  if (expected)
    expect(
      within(list)
        .getAllByRole("option")
        .map((o) => o.textContent),
    ).toEqual(expected);
  await userEvent.click(within(list).getByRole("option", { name: version }));
  expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: /^Version to add/ })).toHaveTextContent(version);
}

describe("VersionsPage", () => {
  it("lists many versions in a list that scrolls and fits the window", async () => {
    const many = [
      "saas-19.4",
      "saas-19.3",
      "saas-19.2",
      "19.0",
      "saas-18.4",
      "saas-18.3",
      "18.0",
      "17.0",
      "16.0",
    ];
    mocked.odooPublishedVersions.mockResolvedValue({ available: many, latestSaas: "saas-19.4" });
    render(<VersionsPage />);
    await userEvent.click(await screen.findByRole("button", { name: /^Version to add/ }));
    const list = screen.getByRole("listbox", { name: "Versions Odoo publishes" });
    expect(within(list).getAllByRole("option")).toHaveLength(7);
    expect(list).toHaveClass("version-list");
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
  });

  it("lists the versions here with their editions, size and last update", async () => {
    render(<VersionsPage />);
    const saas = await screen.findByRole("group", { name: "Odoo 19.2" });
    expect(saas).toHaveTextContent("Community + Enterprise · 2.8 GB · updated today");
    const own = screen.getByRole("group", { name: "Odoo 19.0" });
    expect(own).toHaveTextContent("your own folder");
    expect(within(own).getByRole("button", { name: "Update now" })).toBeDisabled();
  });

  it("updates and removes a version", async () => {
    render(<VersionsPage />);
    const saas = await screen.findByRole("group", { name: "Odoo 19.2" });
    await userEvent.click(within(saas).getByRole("button", { name: "Update now" }));
    expect(mocked.updateOdooVersion).toHaveBeenCalledWith("saas-19.2");
    await userEvent.click(within(saas).getByRole("button", { name: "Remove" }));
    expect(mocked.removeOdooVersion).toHaveBeenCalledWith("saas-19.2");
  });

  it("shows the versions here at once, while GitHub's list is still loading", async () => {
    mocked.odooPublishedVersions.mockReturnValue(new Promise(() => {}));
    render(<VersionsPage />);
    expect(await screen.findByRole("group", { name: "Odoo 19.2" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Loading available versions…");
  });

  it("says when GitHub cannot be reached", async () => {
    mocked.odooPublishedVersions.mockRejectedValue("GitHub did not answer within 20 s.");
    render(<VersionsPage />);
    expect(await screen.findByText(/Could not load Odoo versions/)).toHaveTextContent(
      "GitHub did not answer within 20 s.",
    );
  });

  it("shows where each version's files are, and where downloads go", async () => {
    render(<VersionsPage />);
    const saas = await screen.findByRole("group", { name: "Odoo 19.2" });
    expect(saas).toHaveTextContent("/home/me/odoo-versions/saas-19.2");
    expect(screen.getByRole("group", { name: "Odoo 19.0" })).toHaveTextContent(
      "/home/me/odev/worktrees/19.0/odoo",
    );
    expect(screen.getByText(/Downloads go to/)).toHaveTextContent(
      "/home/me/odoo-versions/<version>/odoo (Community) and /enterprise (Enterprise)",
    );
  });

  it("downloads Community then Enterprise, showing each one's progress until it is ready", async () => {
    mocked.githubStatus.mockResolvedValue({
      installed: true,
      connected: true,
      enterprise: true,
      unreachable: false,
    });
    render(<VersionsPage />);
    expect(await screen.findByRole("radio", { name: "Community + Enterprise" })).toBeChecked();
    await choose("18.0", ["18.0"]);
    await userEvent.click(screen.getByRole("button", { name: "Download" }));
    expect(mocked.downloadOdoo).toHaveBeenCalledWith("18.0", "community");
    // The row stays, with what is happening.
    const row = screen.getByRole("group", { name: "Odoo 18.0" });
    expect(row).toHaveTextContent("Community: starting…");
    act(() =>
      progress({ key: "community:18.0", task: { state: "running", progress: 45, message: "Downloading…" } }),
    );
    expect(row).toHaveTextContent("Community: downloading… 45%");
    act(() =>
      progress({ key: "community:18.0", task: { state: "done", progress: null, message: "Ready." } }),
    );
    await waitFor(() => expect(mocked.downloadOdoo).toHaveBeenCalledWith("18.0", "enterprise"));
    expect(row).toHaveTextContent("Community: ready");
    act(() =>
      progress({
        key: "enterprise:18.0",
        task: { state: "noAccess", progress: null, message: "No access." },
      }),
    );
    await waitFor(() =>
      expect(screen.getByRole("group", { name: "Odoo 18.0" })).toHaveTextContent(
        "Enterprise: no access (needs a GitHub account with Odoo Enterprise access)",
      ),
    );
  });

  it("uses folders the person already has, for a version here or a new one", async () => {
    render(<VersionsPage />);
    const saas = await screen.findByRole("group", { name: "Odoo 19.2" });
    folders.push("/home/me/odev/worktrees/saas-19.2/odoo", "/home/me/odev/worktrees/saas-19.2/enterprise");
    await userEvent.click(within(saas).getByRole("button", { name: "Use a folder…" }));
    expect(mocked.useOdooFolder).toHaveBeenCalledWith(
      "saas-19.2",
      "community",
      "/home/me/odev/worktrees/saas-19.2/odoo",
    );
    expect(mocked.useOdooFolder).toHaveBeenCalledWith(
      "saas-19.2",
      "enterprise",
      "/home/me/odev/worktrees/saas-19.2/enterprise",
    );
    // Already a folder of the person's own: nothing to choose there.
    const own = screen.getByRole("group", { name: "Odoo 19.0" });
    expect(within(own).queryByRole("button", { name: "Use a folder…" })).not.toBeInTheDocument();

    folders.push("/home/me/odoo-18", null);
    await choose("18.0");
    const add = screen.getByRole("button", { name: "Download" }).parentElement!;
    await userEvent.click(within(add).getByRole("button", { name: "Use a folder…" }));
    expect(mocked.useOdooFolder).toHaveBeenCalledWith("18.0", "community", "/home/me/odoo-18");
  });

  it("says whether the GitHub account can download Odoo Enterprise", async () => {
    mocked.githubStatus.mockResolvedValue({
      installed: true,
      connected: true,
      enterprise: true,
      unreachable: false,
    });
    const { unmount } = render(<VersionsPage />);
    const github = await screen.findByRole("group", { name: "GitHub" });
    await waitFor(() => expect(github).toHaveTextContent("Odoo Enterprise: this account has access"));
    unmount();

    mocked.githubStatus.mockResolvedValue({
      installed: true,
      connected: true,
      enterprise: false,
      unreachable: false,
    });
    render(<VersionsPage />);
    await waitFor(() =>
      expect(screen.getByRole("group", { name: "GitHub" })).toHaveTextContent(
        "Odoo Enterprise: no access with this account",
      ),
    );
    // Then only Community can be downloaded.
    const enterprise = await screen.findByRole("radio", { name: "Community + Enterprise" });
    expect(enterprise).toBeDisabled();
    expect(screen.getByRole("radio", { name: "Community only" })).toBeChecked();
  });

  it("downloads Community only when chosen", async () => {
    mocked.githubStatus.mockResolvedValue({
      installed: true,
      connected: true,
      enterprise: true,
      unreachable: false,
    });
    render(<VersionsPage />);
    await choose("18.0");
    await userEvent.click(await screen.findByRole("radio", { name: "Community only" }));
    await userEvent.click(screen.getByRole("button", { name: "Download" }));
    expect(mocked.downloadOdoo).toHaveBeenCalledWith("18.0", "community");
    act(() =>
      progress({ key: "community:18.0", task: { state: "done", progress: null, message: "Ready." } }),
    );
    await waitFor(() => expect(mocked.odooVersions).toHaveBeenCalledTimes(2));
    expect(mocked.downloadOdoo).not.toHaveBeenCalledWith("18.0", "enterprise");
  });

  it("adds Enterprise to a downloaded version that has only Community", async () => {
    mocked.githubStatus.mockResolvedValue({
      installed: true,
      connected: true,
      enterprise: true,
      unreachable: false,
    });
    mocked.odooVersions.mockResolvedValue({
      downloadsFolder: "/home/me/odoo-versions",
      downloaded: [
        {
          version: "17.0",
          community: ready,
          enterprise: { state: "missing" },
          updated: Date.now(),
          sizeBytes: 1024 ** 3,
          communityPath: "/home/me/odoo-versions/17.0/odoo",
          enterprisePath: null,
          pythonReady: true,
        },
      ],
    });
    render(<VersionsPage />);
    const row = await screen.findByRole("group", { name: "Odoo 17.0" });
    await userEvent.click(await within(row).findByRole("button", { name: "Add Enterprise" }));
    expect(mocked.downloadOdoo).toHaveBeenCalledWith("17.0", "enterprise");
    expect(mocked.downloadOdoo).not.toHaveBeenCalledWith("17.0", "community");
  });

  it("adds Enterprise next to Community the person already had in their own folder", async () => {
    mocked.githubStatus.mockResolvedValue({
      installed: true,
      connected: true,
      enterprise: true,
      unreachable: false,
    });
    render(<VersionsPage />);
    // 19.0 is Community from the person's own folder (odev), without Enterprise.
    const own = await screen.findByRole("group", { name: "Odoo 19.0" });
    await userEvent.click(await within(own).findByRole("button", { name: "Add Enterprise" }));
    expect(mocked.downloadOdoo).toHaveBeenCalledWith("19.0", "enterprise");
    expect(mocked.downloadOdoo).not.toHaveBeenCalledWith("19.0", "community");
  });

  it("offers to connect GitHub, only for downloading", async () => {
    render(<VersionsPage />);
    const github = await screen.findByRole("group", { name: "GitHub" });
    expect(github).toHaveTextContent("only needed to download versions");
    await userEvent.click(await within(github).findByRole("button", { name: "Connect GitHub" }));
    expect(mocked.githubConnect).toHaveBeenCalled();
  });
});
