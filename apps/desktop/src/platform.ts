// Which kind of device the app runs on, for the few things that differ on a
// phone: the phone layout (bottom toolbar, panels as bottom sheets, bigger
// touch targets) and features a phone cannot have (show in folder, other
// editors' project files, keyboard shortcuts, Piper's read aloud).
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { readCode } from "./syncMath";

const UA = () => (typeof navigator === "undefined" ? "" : navigator.userAgent);
const TOUCH = () => (typeof navigator === "undefined" ? 0 : navigator.maxTouchPoints || 0);

/** True on an iPhone or iPad. An iPad's web view says "Macintosh" like a Mac
 * does, but a Mac has no touch screen. */
export function isIos(ua: string = UA(), touchPoints: number = TOUCH()): boolean {
  return /iPhone|iPad|iPod/i.test(ua) || (/Macintosh/i.test(ua) && touchPoints > 1);
}

/** True on an Android phone or tablet. */
export function isAndroid(ua: string = UA()): boolean {
  return /Android/i.test(ua);
}

/** The line under "Your video is ready" that says where to find it on a
 * phone: on Android the gallery copy in Movies › Qassa (or, on Android 9 and
 * older or when that copy failed, the app's folder, which uninstalling
 * deletes); on iOS the Files app. Nothing on a computer ("Show in folder"). */
export function exportNote(device: "android" | "ios" | "computer", place?: string | null): { key: "exportedInGalleryAndroid" | "exportedInAppAndroid" | "exportedInFilesIos"; place: string } | null {
  if (device === "ios") return { key: "exportedInFilesIos", place: "" };
  if (device !== "android") return null;
  if (place) return { key: "exportedInGalleryAndroid", place: place.split("/").filter(Boolean).join(" › ") };
  return { key: "exportedInAppAndroid", place: "" };
}

/** True on a phone or tablet (Android, iOS). `?phone=1` or `?phone=0` in the
 * address forces it, to try the phone layout on a computer. */
export function isPhone(ua: string = UA(), search: string = typeof location === "undefined" ? "" : location.search, touchPoints: number = TOUCH()): boolean {
  const forced = new URLSearchParams(search).get("phone");
  if (forced === "1") return true;
  if (forced === "0") return false;
  return /Android/i.test(ua) || isIos(ua, touchPoints);
}

/** What a phone does not offer: keyboard shortcuts; read aloud (Piper is a
 * program a phone cannot run); and copied voices and moved lips ("Your
 * voice", "Change voice", "Use my voice", "Your presenter", "Match lips"),
 * whose models run in programs (the AI helper, PyTorch) a phone does not
 * have; and recording the screen ("My screen"), which a phone's webview
 * cannot share. Ids are the More menu's items and Home's settings. */
export const COMPUTERS_ONLY: readonly string[] = ["shortcuts", "speak", "changeVoice", "lipSync", "home-voice", "home-presenter", "fix-word-mine", "nf-screen", "stage3d"];

/** True in the browser version (set by src/web/boot.ts before the app starts). */
export function isWeb(): boolean {
  return typeof window !== "undefined" && !!(window as { __QASSA_WEB__?: boolean }).__QASSA_WEB__;
}

/** What the browser preview leaves to the desktop app for now: the heavy
 * on-device AI (copied voices, moved lips, read aloud, the AI pack), the
 * microphone and screen recorders (desktop programs), sync and stock. */
export const DESKTOP_FOR_NOW: readonly string[] = ["voice", "speak", "changeVoice", "lipSync", "home-voice", "home-presenter", "home-ai", "home-sync", "home-stock", "fix-word-mine", "nf-screen", "stage3d"];

/** Whether this device offers `id` (see COMPUTERS_ONLY and DESKTOP_FOR_NOW). */
export function offered(id: string, phone: boolean = isPhone(), web: boolean = isWeb()): boolean {
  return !(phone && COMPUTERS_ONLY.includes(id)) && !(web && DESKTOP_FOR_NOW.includes(id));
}

/** Shows a file in its folder on a computer. A phone has no folders to
 * show (the file stays in the Qassa folder), and end-to-end tests turn it
 * off with `window.__qassaNoOpen`. */
export function revealOnComputer(file: string, phone: boolean = isPhone(), reveal: (file: string) => Promise<void> = revealItemInDir): Promise<void> {
  if ((globalThis as { __qassaNoOpen?: boolean }).__qassaNoOpen || phone) return Promise.resolve();
  return reveal(file);
}

/** Marks the page so the phone layout in phone.css applies. */
export function markPhone(root: HTMLElement = document.documentElement): boolean {
  const phone = isPhone();
  root.classList.toggle("phone", phone);
  return phone;
}

/** Reads a pairing code from what the camera scanned: the QR on the computer
 * holds "qassa://pair/123456789"; a code typed into another QR app works too.
 * Null when the scan is not a Qassa pairing code. */
export function codeFromScan(text: string): string | null {
  const t = text.trim();
  const m = /^qassa:\/\/pair\/(.+)$/i.exec(t);
  return readCode(m ? m[1] : t);
}
