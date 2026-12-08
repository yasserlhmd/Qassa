// The browser version ("Qassa in the browser"): the same app with the
// platform layer in src/web instead of Tauri. Built by scripts/build-web.sh.
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  // Works from any folder (GitHub Pages serves it under /Qassa/app/).
  base: "./",
  build: {
    outDir: "dist-web",
    emptyOutDir: true,
    target: "es2022",
    rollupOptions: { input: "web.html" },
    chunkSizeWarningLimit: 4000,
  },
  server: { port: 1430 },
});
