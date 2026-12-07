// After the browser build: web.html becomes index.html (GitHub Pages opens
// that), and a 404.html sends unknown addresses back to the app.
import { copyFileSync, existsSync, renameSync } from "node:fs";
import { resolve } from "node:path";

const out = resolve(import.meta.dirname, "../dist-web");
if (existsSync(resolve(out, "web.html"))) renameSync(resolve(out, "web.html"), resolve(out, "index.html"));
copyFileSync(resolve(out, "index.html"), resolve(out, "404.html"));
console.log("Browser version ready in", out);
