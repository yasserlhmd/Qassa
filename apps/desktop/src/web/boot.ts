// Entry point of the browser version ("Qassa in the browser", a preview):
// installs the stand-in for Tauri's bridge, then starts the very same app
// as the desktop. See docs/web.md.
import { emit, install } from "./bridge";
import { handlers, missing } from "./commands";
import { dropFiles } from "./dialog";
import { engine } from "./engine";
import { isPhone } from "../platform";
import { keepStorage } from "./store";
import "./web.css";

const DOWNLOAD = "https://yasserlhmd.github.io/Qassa/";

function badge(): void {
  const ar = (localStorage.getItem("qassa.lang") ?? navigator.language).startsWith("ar");
  const el = document.createElement("div");
  el.className = "web-preview-badge";
  el.setAttribute("role", "note");
  el.dir = ar ? "rtl" : "ltr";
  el.innerHTML = ar
    ? `<span>نسخة تجريبية في المتصفح</span><a href="${DOWNLOAD}" target="_blank" rel="noopener">حمّل التطبيق</a><button aria-label="إخفاء">✕</button>`
    : `<span>Browser preview</span><a href="${DOWNLOAD}" target="_blank" rel="noopener">Get the desktop app</a><button aria-label="Hide">✕</button>`;
  el.querySelector("button")!.addEventListener("click", () => el.remove());
  document.body.appendChild(el);
  // On a small screen the note would sit over the bottom toolbar, so it
  // goes away by itself after a few seconds.
  if (document.documentElement.classList.contains("phone")) setTimeout(() => el.remove(), 5000);
}

/** A phone-sized window gets the phone layout (bottom toolbar, panels as
 * sheets, big touch targets), like the phone app, even on a computer whose
 * window was made narrow. Checked again whenever the window changes size or
 * the phone is turned. */
export function wantsPhoneLayout(width: number, height: number, phone: boolean = isPhone()): boolean {
  return phone || width < 820 || (height < 520 && width < 1000);
}

function fitLayout(): void {
  const apply = () => document.documentElement.classList.toggle("phone", wantsPhoneLayout(innerWidth, innerHeight));
  apply();
  addEventListener("resize", apply);
}

function unsupported(why: string): void {
  document.getElementById("root")!.innerHTML = `<div class="web-unsupported"><h2>Qassa needs a newer browser</h2><p>${why}</p><p>Recent Chrome, Edge and Firefox work best. Or <a href="${DOWNLOAD}">get the desktop app</a>.</p></div>`;
}

async function start(): Promise<void> {
  if (typeof WebAssembly === "undefined" || typeof indexedDB === "undefined") {
    unsupported("This browser cannot run Qassa's engine (WebAssembly) or keep your videos (IndexedDB).");
    return;
  }
  (window as unknown as { __QASSA_WEB__: boolean }).__QASSA_WEB__ = true;
  document.documentElement.classList.add("web");
  install(handlers, missing);
  dropFiles(
    (paths, x, y) => emit("tauri://drag-drop", { paths, position: { x, y } }),
    (kind, x, y) => emit(kind === "leave" ? "tauri://drag-leave" : `tauri://drag-${kind}`, kind === "leave" ? null : { paths: [], position: { x, y } }),
  );
  keepStorage();
  // Start downloading the engine right away, while the screens load.
  engine().catch((e) => console.error("Qassa engine failed to load", e));
  await import("../main");
  fitLayout();
  badge();
}

void start();
