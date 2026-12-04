import { useCallback, useEffect, useLayoutEffect, useRef } from "react";

/**
 * A function that keeps the same identity for the component's life but always
 * runs the latest `fn`. Hand it to memoised children so they don't redraw
 * just because a parent re-rendered (the playhead moves 60 times a second).
 */
export function useStableCallback<A extends unknown[], R>(fn: (...args: A) => R): (...args: A) => R {
  const ref = useRef(fn);
  useLayoutEffect(() => {
    ref.current = fn;
  });
  return useCallback((...args: A) => ref.current(...args), []);
}

/**
 * While `open`, a press outside `box` or the Escape key calls `onClose`.
 * Every pop-over menu in the app closes this way.
 */
export function useDismiss(open: boolean, box: React.RefObject<HTMLElement | null>, onClose: () => void) {
  const close = useStableCallback(onClose);
  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => {
      if (!box.current?.contains(e.target as Node)) close();
    };
    const esc = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    window.addEventListener("pointerdown", away);
    window.addEventListener("keydown", esc);
    return () => {
      window.removeEventListener("pointerdown", away);
      window.removeEventListener("keydown", esc);
    };
  }, [open, box, close]);
}
