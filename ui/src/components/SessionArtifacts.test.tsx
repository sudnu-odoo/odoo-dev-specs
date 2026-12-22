import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ArtifactFile, ArtifactList, type ArtifactSource } from "./SessionArtifacts";

const source = (): ArtifactSource => ({
  overview: vi.fn(async () => ({
    drawings: [
      { sessionId: "s1", title: "Delivery", updatedAt: 0, elements: 12 },
      { sessionId: "s2", title: "Invoicing", updatedAt: 0, elements: 4 },
    ],
    files: [
      {
        name: "notes.md",
        shown: "notes.md",
        sessionId: "s1",
        sessionTitle: "Delivery",
        output: false,
        bytes: 5,
      },
      {
        name: "Stock check.xlsx",
        shown: "Stock check.xlsx",
        sessionId: "s1",
        sessionTitle: "Delivery",
        output: true,
        bytes: 7,
      },
      { name: "plan.pdf", shown: "plan.pdf", sessionId: null, sessionTitle: null, output: false, bytes: 9 },
      {
        name: "other.md",
        shown: "other.md",
        sessionId: "s2",
        sessionTitle: "Invoicing",
        output: false,
        bytes: 5,
      },
    ],
  })),
  openFile: vi.fn(async (_p: string, _s: string | null, name: string) => {
    if (name.endsWith(".xlsx")) throw new Error("This file is not text.");
    return { text: "# Notes\n\nThey ship weekly.", image: null };
  }),
  launchFile: vi.fn(async () => {}),
});

describe("SessionArtifacts", () => {
  it("lists this session's drawing and files, the project's files and other drawings", async () => {
    const onShow = vi.fn();
    render(<ArtifactList project="Acme" sessionId="s1" title="Delivery" source={source()} onShow={onShow} />);
    const own = await screen.findByRole("region", { name: "This session" });
    expect(own).toHaveTextContent("12 elements");
    // Another session's attachment is not this session's.
    expect(screen.queryByText("other.md")).toBeNull();
    await userEvent.click(within(own).getByRole("button", { name: /notes\.md/ }));
    expect(onShow).toHaveBeenCalledWith({
      kind: "file",
      name: "notes.md",
      shown: "notes.md",
      sessionId: "s1",
      output: false,
    });
    await userEvent.click(screen.getByRole("button", { name: /plan\.pdf/ }));
    expect(onShow).toHaveBeenLastCalledWith({
      kind: "file",
      name: "plan.pdf",
      shown: "plan.pdf",
      sessionId: null,
      output: false,
    });
    const made = screen.getByRole("region", { name: "Outputs" });
    await userEvent.click(within(made).getByRole("button", { name: /Stock check\.xlsx/ }));
    expect(onShow).toHaveBeenLastCalledWith({
      kind: "file",
      name: "Stock check.xlsx",
      shown: "Stock check.xlsx",
      sessionId: "s1",
      output: true,
    });
    const others = screen.getByRole("region", { name: "Other drawings in this project" });
    await userEvent.click(within(others).getByRole("button", { name: /Invoicing/ }));
    expect(onShow).toHaveBeenLastCalledWith({ kind: "drawing", sessionId: "s2", title: "Invoicing" });
  });

  it("shows a text file in place, and offers the file's own app when it cannot", async () => {
    const s = source();
    const { rerender } = render(
      <ArtifactFile
        project="Acme"
        item={{ kind: "file", name: "notes.md", shown: "notes.md", sessionId: "s1", output: false }}
        source={s}
      />,
    );
    expect(await screen.findByText("They ship weekly.")).toBeInTheDocument();
    rerender(
      <ArtifactFile
        project="Acme"
        item={{ kind: "file", name: "a.xlsx", shown: "a.xlsx", sessionId: null, output: false }}
        source={s}
      />,
    );
    await userEvent.click(await screen.findByRole("button", { name: "Open in its app" }));
    expect(s.launchFile).toHaveBeenCalledWith("Acme", "a.xlsx", null, false);
  });
});
