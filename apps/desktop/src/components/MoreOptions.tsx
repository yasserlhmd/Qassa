import { useState, type ReactNode } from "react";
import { useT, type Key } from "../i18n";
import "../moreOptions.css";

/** Progressive disclosure (docs/UX.md rule 12): a panel shows its few
 * essential controls; everything else waits behind this, closed by default,
 * with defaults that need no touching. The contents stay mounted while
 * closed, so a job started inside keeps running. Whether it is open is
 * remembered per panel: someone who opens it once has said they want it. */
export function MoreOptions(p: { id: string; children: ReactNode; label?: Key; hint?: Key }) {
  const t = useT();
  const key = `qassa.more.${p.id}`;
  const [open, setOpen] = useState(() => {
    try {
      return localStorage.getItem(key) === "1";
    } catch {
      return false;
    }
  });
  return (
    <details
      className="more-options"
      open={open}
      onToggle={(e) => {
        const now = (e.currentTarget as HTMLDetailsElement).open;
        setOpen(now);
        try {
          localStorage.setItem(key, now ? "1" : "0");
        } catch {
          /* storage unavailable */
        }
      }}
      data-testid={`more-${p.id}`}
    >
      <summary className="more-options-summary">
        <span className="more-options-chevron" aria-hidden />
        <span>{t(p.label ?? "moreOptions")}</span>
        {p.hint && <span className="more-options-hint">{t(p.hint)}</span>}
      </summary>
      <div className="more-options-body">{p.children}</div>
    </details>
  );
}
