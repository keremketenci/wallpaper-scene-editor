import { useEffect, useRef, type RefObject } from "react";
import type { Point } from "@/lib/backend";

/** Radius of a brush on the screen. */
export const BRUSH = { min: 1, max: 80 };

/** Colors of the ring around the pointer. */
export const ERASES = "#ef4444";
export const RESTORES = "#22c55e";

/** What the pointer looks like while something is painted. */
export interface Brush {
  /** On the screen. */
  radius: number;
  erase: boolean;
  /** Of the ring while it does not erase. */
  color: string;
}

/**
 * Draws a line of this width, also with only one point. A very thin one fills whole pixels, with nothing
 * around them; `retouch` in cutout.rs does the same.
 */
export function drawLine(context: CanvasRenderingContext2D, points: Point[], width: number, style: string | CanvasPattern) {
  if (width < 1.5) {
    context.fillStyle = style;
    points.forEach((point, i) => {
      const [x, y] = point.map(Math.floor);
      const [fromX, fromY] = points[Math.max(0, i - 1)].map(Math.floor);
      const steps = Math.max(Math.abs(x - fromX), Math.abs(y - fromY));
      for (let k = i && steps ? 1 : 0; k <= steps; k++) {
        const part = steps ? k / steps : 0;
        context.fillRect(Math.floor(fromX + (x - fromX) * part + 0.5), Math.floor(fromY + (y - fromY) * part + 0.5), 1, 1);
      }
    });
    return;
  }
  context.strokeStyle = style;
  context.lineWidth = width;
  context.lineCap = context.lineJoin = "round";
  context.beginPath();
  context.moveTo(...points[0]);
  for (const p of points) context.lineTo(...p);
  context.stroke();
}

/** One step larger or smaller, by about a seventh. */
export function resized(radius: number, larger: boolean): number {
  const next = larger ? Math.max(radius + 1, radius * 1.15) : Math.min(radius - 1, radius / 1.15);
  return Math.min(BRUSH.max, Math.max(BRUSH.min, Math.round(next)));
}

/** The key belongs to a text field. Sliders have an input too, but nothing can be typed there. */
export function isTyping(e: KeyboardEvent): boolean {
  return e.target instanceof HTMLInputElement && e.target.type !== "range";
}

interface BrushKeys {
  onSize: (larger: boolean) => void;
  onErase: (erase: boolean) => void;
}

/**
 * The keys of other paint programs: [ and ] for the size, E to erase and B to paint. Where other
 * letters are on the keys of [ and ], such as on a Turkish keyboard, these work too. `null`: nothing
 * is painted. They only count while the page is on the screen.
 */
export function useBrushKeys(page: RefObject<HTMLElement | null>, keys: BrushKeys | null) {
  const latest = useRef(keys);
  latest.current = keys;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const now = latest.current;
      if (!now || isTyping(e) || !page.current?.getClientRects().length) return;
      const plain = !e.ctrlKey && !e.altKey && !e.metaKey;
      const is = (key: string, code: string) => e.key.toLowerCase() === key || (plain && e.code === code);
      if (is("[", "BracketLeft")) now.onSize(false);
      else if (is("]", "BracketRight")) now.onSize(true);
      else if (plain && !e.repeat && e.code === "KeyE") now.onErase(true);
      else if (plain && !e.repeat && e.code === "KeyB") now.onErase(false);
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [page]);
}
