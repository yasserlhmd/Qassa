import { useEffect, useRef } from "react";
import { api, type ProjectSummary } from "../api";

/** The first picture of a video, for lists. */
export function ProjectThumb({ project, size = 320 }: { project: ProjectSummary; size?: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const portrait = project.height > project.width;
  useEffect(() => {
    if (project.clips === 0) return;
    let alive = true;
    api
      .projectThumbnail(project.path, size, size)
      .then((img) => {
        const c = ref.current;
        if (!alive || !c) return;
        c.width = img.width;
        c.height = img.height;
        c.getContext("2d")?.putImageData(img, 0, 0);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [project.path, project.modified, project.clips, size]);
  return (
    <span className="thumb">
      <canvas ref={ref} className={portrait ? "thumb-portrait" : "thumb-wide"} />
    </span>
  );
}
