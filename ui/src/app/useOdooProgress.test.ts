import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const odooProgress = vi.fn<(id: string) => Promise<string | null>>();
vi.mock("../lib/api", () => ({ api: { odooProgress: (id: string) => odooProgress(id) } }));

import { useOdooProgress } from "./useOdooProgress";

afterEach(() => {
  vi.useRealTimers();
  odooProgress.mockReset();
});

describe("useOdooProgress", () => {
  it("shows what the Odoo action waits for while the reply runs, then clears", async () => {
    vi.useFakeTimers();
    odooProgress.mockResolvedValueOnce("Creating database…");
    odooProgress.mockResolvedValue("Installing client modules… 2 of 5");
    const { result, rerender } = renderHook(({ running }) => useOdooProgress("s1", running), {
      initialProps: { running: true },
    });
    await act(async () => {});
    expect(result.current).toBe("Creating database…");

    await act(async () => void vi.advanceTimersByTime(1000));
    expect(result.current).toBe("Installing client modules… 2 of 5");

    rerender({ running: false });
    expect(result.current).toBeNull();
  });

  it("asks nothing when no reply runs", () => {
    renderHook(() => useOdooProgress("s1", false));
    expect(odooProgress).not.toHaveBeenCalled();
  });
});
