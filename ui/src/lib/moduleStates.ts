import type { CantInstallReason } from "./bindings/CantInstallReason";
import type { ModuleState } from "./bindings/ModuleState";
import type { ModuleStatus } from "./bindings/ModuleStatus";

/** How a state looks: quiet when fine, accent when there is something to do. */
export type Tone = "ok" | "act" | "bad" | "gone";

const LABELS: Record<ModuleState["kind"], [string, Tone]> = {
  upToDate: ["Up to date", "ok"],
  updateReady: ["Update ready", "act"],
  notInstalled: ["Not installed", "act"],
  cantInstall: ["Can't install", "bad"],
  removedFromFolder: ["Removed from folder", "gone"],
};

export function stateLabel(state: ModuleState): string {
  return LABELS[state.kind][0];
}

export function stateTone(state: ModuleState): Tone {
  return LABELS[state.kind][1];
}

/** One plain sentence on why a module cannot be installed. */
export function reasonText(reason: CantInstallReason): string {
  switch (reason.kind) {
    case "missingDependency":
      return `Needs “${reason.module}”, which isn't in the client's modules or in this Odoo.`;
    case "otherVersion":
      return `Built for Odoo ${reason.version}.`;
    case "odooError":
      return "Odoo could not install it.";
  }
}

/** The worst first, so a summary names what needs the person. */
const SEVERITY: ModuleState["kind"][] = ["cantInstall", "notInstalled", "updateReady", "removedFromFolder"];

/**
 * A database's client modules in one cell of the list: "5 of 5 up to date",
 * "3 of 5 · 1 can't install", or nothing when it has none.
 */
export function summarize(modules: ModuleStatus[]): { text: string; tone: Tone } | null {
  const inProject = modules.filter((m) => m.state.kind !== "removedFromFolder");
  if (modules.length === 0) return null;
  const upToDate = inProject.filter((m) => m.state.kind === "upToDate").length;
  const worst = SEVERITY.find((kind) => modules.some((m) => m.state.kind === kind));
  if (!worst) return { text: `${upToDate} of ${inProject.length} up to date`, tone: "ok" };
  const count = modules.filter((m) => m.state.kind === worst).length;
  const [label, tone] = LABELS[worst];
  return { text: `${upToDate} of ${inProject.length} · ${count} ${label.toLowerCase()}`, tone };
}
