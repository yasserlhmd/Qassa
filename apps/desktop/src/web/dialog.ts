// The file picker in the browser: a hidden <input type="file">. Picked
// files are kept (media.keep) and their made-up paths returned, like the
// desktop picker returns real ones.

import { keep } from "./media";

/** Some browsers never say a picker was closed: give up after this. */
const PATIENCE = 10 * 60_000;

export function pickFiles(filters: { extensions: string[] }[], multiple: boolean): Promise<string[]> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.multiple = multiple;
    const exts = filters.flatMap((f) => f.extensions).filter((e) => e && e !== "*");
    if (exts.length) input.accept = exts.map((e) => `.${e}`).join(",");
    input.style.display = "none";
    document.body.appendChild(input);
    let finished = false;
    const finish = async (files: File[]) => {
      if (finished) return;
      finished = true;
      input.remove();
      resolve(await Promise.all(files.map(keep)));
    };
    input.addEventListener("change", () => finish(Array.from(input.files ?? [])));
    input.addEventListener("cancel", () => finish([]));
    window.setTimeout(() => finish([]), PATIENCE);
    input.click();
  });
}

/** Files dropped on the page become a drop of paths, as on the desktop. */
export function dropFiles(onDrop: (paths: string[], x: number, y: number) => void, onHover: (kind: "enter" | "over" | "leave", x: number, y: number) => void): void {
  let depth = 0;
  const hasFiles = (e: DragEvent) => Array.from(e.dataTransfer?.types ?? []).includes("Files");
  window.addEventListener("dragenter", (e) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    if (depth++ === 0) onHover("enter", e.clientX, e.clientY);
  });
  window.addEventListener("dragover", (e) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    onHover("over", e.clientX, e.clientY);
  });
  window.addEventListener("dragleave", (e) => {
    if (!hasFiles(e)) return;
    if (--depth <= 0) {
      depth = 0;
      onHover("leave", e.clientX, e.clientY);
    }
  });
  window.addEventListener("drop", async (e) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    depth = 0;
    const paths = await Promise.all(Array.from(e.dataTransfer?.files ?? []).map(keep));
    if (paths.length) onDrop(paths, e.clientX, e.clientY);
  });
}
