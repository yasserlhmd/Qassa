// Which kind of device the app runs on, for the few things that differ on a
// phone: the phone layout (bottom toolbar, panels as bottom sheets, bigger
// touch targets) and features a phone cannot have (show in folder, other
// editors' project files, keyboard shortcuts, Piper's read aloud).
import { readCode } from "./syncMath";

/** True on a phone or tablet (Android, iOS). `?phone=1` or `?phone=0` in the
 * address forces it, to try the phone layout on a computer. */
export function isPhone(ua: string = typeof navigator === "undefined" ? "" : navigator.userAgent, search: string = typeof location === "undefined" ? "" : location.search): boolean {
  const forced = new URLSearchParams(search).get("phone");
  if (forced === "1") return true;
  if (forced === "0") return false;
  return /Android|iPhone|iPad|iPod/i.test(ua);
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
