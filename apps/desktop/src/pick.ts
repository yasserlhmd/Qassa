// Every file picker except "Add clips" (whose import copies files itself)
// goes through here. On a phone the system picker hands out addresses the
// engine cannot open: Android's content:// ones, and iOS's file:// copies in
// a temporary folder that iOS empties when it likes. Each picked file is
// first copied into Qassa's folder, and the copy is what the app uses.
import { open, type OpenDialogOptions } from "@tauri-apps/plugin-dialog";
import { api } from "./api";
import { isIos, isPhone } from "./platform";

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

export const MEDIA_EXTENSIONS = [
  "mp4", "mov", "mkv", "webm", "avi", "m4v",
  "mp3", "wav", "m4a", "aac", "ogg", "opus", "flac",
  "png", "jpg", "jpeg", "webp", "gif",
];

/** "Add clips": what was picked, for `importMedia` (which copies files itself
 * on a phone). On an iPhone or iPad this opens the photo library, where
 * people keep what they film; `fromFiles` opens the Files app instead, for
 * sound and everything else. End-to-end tests answer it themselves. */
export async function pickMedia(fromFiles = false): Promise<string[]> {
  const hook = (window as { __qassaPickFiles?: () => string[] }).__qassaPickFiles;
  if (hook) return hook();
  return pickedList(isIos() && !fromFiles ? await open({ multiple: true, pickerMode: "media" }) : await open({ multiple: true, filters: [{ name: "Video, audio, photos", extensions: MEDIA_EXTENSIONS }] }));
}
