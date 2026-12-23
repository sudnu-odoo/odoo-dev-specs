import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { ProviderUsage } from "../lib/bindings/ProviderUsage";
import UsageStatus, { untilText } from "./UsageStatus";

const inTwoDays = new Date(Date.now() + (2 * 24 + 14) * 3600_000 + 60_000).toISOString();
const CLAUDE: ProviderUsage = {
  provider: "claude",
  plan: "Team",
  session: { usedPercent: 0, resetsAt: null },
  weekly: { usedPercent: 44.2, resetsAt: inTwoDays },
  available: true,
  error: null,
  updatedAt: Date.now(),
};
const AGY: ProviderUsage = {
  provider: "antigravity",
  plan: null,
  session: null,
  weekly: null,
  available: false,
  error: null,
  updatedAt: null,
};

describe("UsageStatus", () => {
  it("shows each service's busiest window, and opens every service with its reset", async () => {
    const load = vi.fn(async () => [CLAUDE, AGY]);
    render(<UsageStatus load={load} />);
    const bar = await screen.findByRole("button", { name: "AI usage" });
    await waitFor(() => expect(bar).toHaveTextContent("44%"));
    expect(bar).toHaveTextContent("--");
    expect(load).toHaveBeenCalledWith(false);

    await userEvent.click(bar);
    const panel = screen.getByRole("dialog", { name: "Usage" });
    expect(panel).toHaveTextContent("Claude · Team");
    expect(panel).toHaveTextContent("2d 14h");
    expect(panel).toHaveTextContent("Usage unavailable");
  });

  it("points at a service to see its windows; a failed refresh says the data is cached", async () => {
    const load = vi.fn(async () => [{ ...CLAUDE, error: "Claude usage is rate limited right now." }, AGY]);
    render(<UsageStatus load={load} />);
    await userEvent.click(await screen.findByRole("button", { name: "AI usage" }));
    await userEvent.hover(await screen.findByText("Claude"));
    const detail = screen.getByRole("region", { name: "Claude usage" });
    expect(within(detail).getByRole("meter", { name: "Claude Weekly" })).toHaveAttribute(
      "aria-valuenow",
      "44",
    );
    expect(detail).toHaveTextContent("Refresh failed — showing cached data");
    expect(detail).toHaveTextContent("rate limited");
  });

  it("refreshes at once from the reload button, spinning while it checks", async () => {
    let finish!: (u: ProviderUsage[]) => void;
    const load = vi.fn(async () => [CLAUDE, AGY]);
    render(<UsageStatus load={load} />);
    await screen.findByText("44%");
    load.mockImplementationOnce(() => new Promise((done) => (finish = done)));
    const reload = screen.getByRole("button", { name: "Refresh usage" });
    await userEvent.click(reload);
    expect(load).toHaveBeenLastCalledWith(true);
    expect(reload).toHaveAttribute("aria-busy", "true");
    finish([{ ...CLAUDE, weekly: { usedPercent: 50, resetsAt: null } }, AGY]);
    expect(await screen.findByText("50%")).toBeInTheDocument();
    expect(reload).not.toHaveAttribute("aria-busy");
  });

  it("words the time to a reset", () => {
    const now = 0;
    expect(untilText((2 * 24 + 14) * 3600_000, now)).toBe("2d 14h");
    expect(untilText(3 * 3600_000 + 20 * 60_000, now)).toBe("3h 20m");
    expect(untilText(-5, now)).toBe("0m");
  });
});
