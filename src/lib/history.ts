import { useEffect, useRef, useState, type RefObject } from "react";
import { isTyping } from "@/lib/brush";

/** More steps than anyone takes back. */
const MOST = 100;
/** Changes that follow each other faster than this are one step: the mouse wheel, a key that is held down. In ms. */
const QUICK = 500;

/**
 * Remembers what "now" was before each change. Everything that happens while a mouse button is held
 * down, such as dragging a point or a slider, is one step. The parts of "now" are compared by identity.
 */
export function useHistory<T extends object>(now: T, restore: (old: T) => void) {
  const [past, setPast] = useState<T[]>([]);
  const settled = useRef(now);
  /** The next change is not a step: something else was opened, or a step was taken back. */
  const skip = useRef<"no" | "keep" | "clear">("no");
  const pressed = useRef(false);
  /** Counts how often a mouse button was pressed. */
  const presses = useRef(0);
  const last = useRef<{ at: number; press: number } | null>(null);
  const [, setReleased] = useState(0);

  useEffect(() => {
    const down = () => {
      pressed.current = true;
      presses.current++;
    };
    const up = () => {
      pressed.current = false;
      setReleased((n) => n + 1);
    };
    window.addEventListener("pointerdown", down, true);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
    return () => {
      window.removeEventListener("pointerdown", down, true);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
    };
  }, []);

  const same = (a: T, b: T) => (Object.keys(a) as (keyof T)[]).every((k) => a[k] === b[k]);
  useEffect(() => {
    const before = settled.current;
    const how = skip.current;
    skip.current = "no";
    if (how !== "no") {
      if (how === "clear") setPast([]);
      settled.current = now;
      last.current = null;
      return;
    }
    if (pressed.current || same(now, before)) return;
    const at = performance.now();
    const press = presses.current;
    const goesOn = last.current !== null && last.current.press === press && at - last.current.at < QUICK;
    if (!goesOn) setPast((old) => [...old.slice(1 - MOST), before]);
    last.current = { at, press };
    settled.current = now;
  });

  return {
    canUndo: past.some((old) => !same(old, now)),
    undo: () => {
      let n = past.length - 1;
      while (n >= 0 && same(past[n], now)) n--;
      if (n < 0 || pressed.current) return;
      skip.current = "keep";
      setPast(past.slice(0, n));
      restore(past[n]);
    },
    /** Call it together with showing something else. */
    opened: (keep: boolean) => {
      skip.current = keep ? "keep" : "clear";
    },
    /** Call it together with a change that is not a step, but that the steps before have to follow. */
    rewrite: (change: (old: T) => T) => {
      if (skip.current === "no") skip.current = "keep";
      setPast((old) => old.map(change));
    },
  };
}

/** Ctrl+Z, while the page is on the screen. In a text field it takes back what was typed there. */
export function useUndoKey(page: RefObject<HTMLElement | null>, undo: () => void) {
  const latest = useRef(undo);
  latest.current = undo;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.shiftKey || e.altKey || e.key.toLowerCase() !== "z" || isTyping(e)) return;
      if (!page.current?.getClientRects().length) return;
      // The browser would take back the last typed name, even outside of its field
      e.preventDefault();
      latest.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [page]);
}
