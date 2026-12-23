import { isTauri } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";

/** Ask where to save a file; null when they cancel (or outside the app). */
export async function pickSavePath(
  title: string,
  suggestedName: string,
  kind: { name: string; extensions: string[] },
): Promise<string | null> {
  if (!isTauri()) return null;
  return (await save({ title, defaultPath: suggestedName, filters: [kind] })) ?? null;
}
