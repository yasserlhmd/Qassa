// Pop-overs (".volume-pop") open above the button that opened them. On a
// short window, or when the tool rows wrap to a second line, a tall one would
// start above the top of the window, where nothing in it can be reached. This
// caps such a pop-over's height so it scrolls inside the window instead.

/** Space kept between a pop-over and the top of the window, in px. */
const EDGE = 8;
/** A pop-over is never squeezed below this, in px. */
const LEAST = 120;

/** The height to cap a pop-over at, or null when it already fits. */
export function popCap(top: number, bottom: number): number | null {
  return top >= EDGE ? null : Math.max(LEAST, Math.round(bottom - EDGE));
}

function fit(el: HTMLElement) {
  el.style.maxHeight = "";
  const r = el.getBoundingClientRect();
  const cap = popCap(r.top, r.bottom);
  if (cap !== null) {
    el.style.maxHeight = `${cap}px`;
    el.style.overflowY = "auto";
  }
}

/** Watches for pop-overs as they open and grow, for the life of the page. */
export function keepPopsOnScreen() {
  // A pop-over grows when "More options" inside it opens: fit it again then.
  const grown = new ResizeObserver((entries) => entries.forEach((e) => fit(e.target as HTMLElement)));
  const opened = (n: Node) => {
    if (!(n instanceof HTMLElement)) return;
    const pops = n.matches(".volume-pop") ? [n] : [...n.querySelectorAll<HTMLElement>(".volume-pop")];
    pops.forEach((p) => {
      fit(p);
      grown.observe(p);
    });
  };
  new MutationObserver((list) => list.forEach((m) => m.addedNodes.forEach(opened))).observe(document.body, { childList: true, subtree: true });
  window.addEventListener("resize", () => document.querySelectorAll<HTMLElement>(".volume-pop").forEach(fit));
}
