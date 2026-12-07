import { useT } from "../i18n";
import type { Key } from "../i18n";
import { ANIMATES } from "../types";
import type { Animate } from "../types";

const ICON: Record<Animate | "none", string> = { none: "•", bounce: "⤒", pulse: "◎", wiggle: "〰", spin: "↻", float: "☁", draw: "✎" };

/** Chips that pick the loop an item keeps doing: still, bounce, pulse, wiggle, spin or float. */
export function AnimateChips(p: { value: Animate | undefined; onPick: (a: Animate | undefined) => void; compact?: boolean; testId: string; draw?: boolean }) {
  const t = useT();
  // Drawing on is for line icons only.
  const all: (Animate | "none")[] = ["none", ...(p.draw ? (["draw"] as Animate[]) : []), ...ANIMATES];
  return (
    <div className={p.compact ? "chips animate-chips compact" : "chips animate-chips"} data-testid={p.testId} role="radiogroup" aria-label={t("animate")}>
      {all.map((a) => {
        const on = (p.value ?? "none") === a;
        const name = t(`animate_${a}` as Key);
        return (
          <button
            key={a}
            className={on ? "chip mini on" : "chip mini"}
            role="radio"
            aria-checked={on}
            title={name}
            aria-label={name}
            data-animate={a}
            onPointerDown={(e) => e.stopPropagation()}
            onClick={() => !on && p.onPick(a === "none" ? undefined : a)}
          >
            <span aria-hidden>{ICON[a]}</span>
            {!p.compact && <span>{name}</span>}
          </button>
        );
      })}
    </div>
  );
}
