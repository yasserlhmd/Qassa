import { invoke } from "@tauri-apps/api/core";
import type { Command, Snapshot, Time } from "./types";

export const api = {
  getProject: () => invoke<Snapshot>("get_project"),
  importMedia: (paths: string[]) => invoke<Snapshot>("import_media", { paths }),
  execute: (command: Command) => invoke<Snapshot>("execute", { command }),
  newId: (prefix: string) => invoke<string>("new_id", { prefix }),
  undo: () => invoke<Snapshot>("undo"),
  redo: () => invoke<Snapshot>("redo"),
  play: (time: Time) => invoke<void>("play", { time: Math.round(time) }),
  pause: () => invoke<void>("pause"),
  syncAudio: () => invoke<void>("sync_audio"),
  exportVideo: (path: string) => invoke<void>("export_video", { path }),
  cancelExport: () => invoke<void>("cancel_export"),
  newProject: () => invoke<Snapshot>("new_project"),
  openProject: (path: string) => invoke<Snapshot>("open_project", { path }),
  saveProject: (path: string) => invoke<Snapshot>("save_project", { path }),
  autosave: () => invoke<Snapshot>("autosave"),
  hasRecovery: () => invoke<boolean>("has_recovery"),
  restoreRecovery: () => invoke<Snapshot>("restore_recovery"),
  discardRecovery: () => invoke<void>("discard_recovery"),
  /** Returns the composited frame; header is width, height as u32 LE. */
  async renderFrame(time: Time, maxWidth: number, maxHeight: number): Promise<ImageData> {
    const buf = await invoke<ArrayBuffer>("render_frame", {
      time: Math.round(time), maxWidth, maxHeight,
    });
    const view = new DataView(buf);
    const w = view.getUint32(0, true);
    const h = view.getUint32(4, true);
    return new ImageData(new Uint8ClampedArray(buf, 8, w * h * 4), w, h);
  },
};

export interface ExportDone { path: string; error: string | null; cancelled: boolean }
