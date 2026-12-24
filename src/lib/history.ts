import { useEffect, useRef, useState } from "react";

/** More steps than anyone takes back. */
const MOST = 100;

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
  const [, setReleased] = useState(0);

  useEffect(() => {
    const down = () => (pressed.current = true);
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

  useEffect(() => {
    const before = settled.current;
    if ((Object.keys(now) as (keyof T)[]).every((k) => now[k] === before[k])) return;
    if (skip.current !== "no") {
      if (skip.current === "clear") setPast([]);
      skip.current = "no";
    } else if (pressed.current) return;
    else setPast((old) => [...old.slice(1 - MOST), before]);
    settled.current = now;
  });

  return {
    canUndo: past.length > 0,
    undo: () => {
      const last: T | undefined = past[past.length - 1];
      if (!last || pressed.current) return;
      skip.current = "keep";
      setPast(past.slice(0, -1));
      restore(last);
    },
    /** Call it together with showing something else. */
    opened: (keep: boolean) => (skip.current = keep ? "keep" : "clear"),
  };
}
