// Every file picker except "Add clips" (whose import copies files itself)
// goes through here. On a phone the system picker hands out addresses the
// engine cannot open: Android's content:// ones, and iOS's file:// copies in
// a temporary folder that iOS empties when it likes. Each picked file is
// first copied into Qassa's folder, and the copy is what the app uses.
import { open, type OpenDialogOptions } from "@tauri-apps/plugin-dialog";
import { api } from "./api";
import { isPhone } from "./platform";

/** What a picker answered, as a list. */
export function pickedList(picked: string | string[] | null | undefined): string[] {
  if (!picked) return [];
  return Array.isArray(picked) ? picked : [picked];
}

/** Paths the app can open: on a phone, copies in Qassa's folder. */
export async function usablePaths(paths: string[], phone: boolean = isPhone(), copy: (paths: string[]) => Promise<string[]> = api.localFiles): Promise<string[]> {
  if (!phone || paths.length === 0) return paths;
  return copy(paths);
}

/** The system picker, then the picked files as paths the app can open. */
export async function pickFiles(options: Omit<OpenDialogOptions, "multiple" | "directory">, multiple = true): Promise<string[]> {
  return usablePaths(pickedList(await open({ ...options, multiple })));
}

/** One file from the system picker, as a path the app can open; null when none was picked. */
export async function pickFile(options: Omit<OpenDialogOptions, "multiple" | "directory">): Promise<string | null> {
  return (await pickFiles(options, false))[0] ?? null;
}
