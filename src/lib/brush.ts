import { useEffect, useRef, type RefObject } from "react";
import type { Point } from "@/lib/backend";

/** Lines thinner than this fill single pixels, so a smaller brush would not paint less. In pixels. */
const THIN = 1.5;

/** Radius in pixels that paints exactly one of them. Just below the limit, so that the next size is larger. */
const SINGLE = 0.49 * THIN;

/** Radius of a brush on the screen. */
const BRUSH = { min: SINGLE, max: 80 };

/** The smallest brush while the picture is shown `zoom` times as large: one pixel of it. */
const smallest = (zoom: number) => Math.min(BRUSH.max / 2, Math.max(BRUSH.min, SINGLE * zoom));

/** The brush as it can be used now. The smallest one stays the smallest one when the zoom changes. */
export const usable = (radius: number, zoom: number) => Math.max(smallest(zoom), radius);

const kept = (radius: number, zoom: number) =>
  radius <= smallest(zoom) * 1.001 ? BRUSH.min : Math.min(BRUSH.max, radius);

/** Where a brush is on its slider, from 0 to 1. Every step of the mouse wheel is about equally far. */
export const sizeToPart = (radius: number, zoom: number) =>
  Math.log(usable(radius, zoom) / smallest(zoom)) / Math.log(BRUSH.max / smallest(zoom));
export const partToSize = (part: number, zoom: number) =>
  kept(smallest(zoom) * (BRUSH.max / smallest(zoom)) ** part, zoom);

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
  if (width < THIN) {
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
  if (points.every(([x, y]) => x === points[0][0] && y === points[0][1])) {
    // A line without any length would not be drawn
    context.fillStyle = style;
    context.beginPath();
    context.arc(...points[0], width / 2, 0, 2 * Math.PI);
    context.fill();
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
export function resized(radius: number, larger: boolean, zoom: number): number {
  const now = usable(radius, zoom);
  return kept(larger ? now * 1.15 : now / 1.15, zoom);
}

/** Inputs where nothing can be typed. */
const NO_TEXT = ["range", "checkbox", "radio", "color"];

/** The key belongs to a text field. */
export function isTyping(e: KeyboardEvent): boolean {
  return e.target instanceof HTMLInputElement && !NO_TEXT.includes(e.target.type);
}

interface BrushKeys {
  onSize: (larger: boolean) => void;
  onErase: (erase: boolean) => void;
  /** Puts the brush away, where something else can be moved too. */
  onMove?: () => void;
}

/**
 * The keys of other paint programs: [ and ] for the size, E to erase, B to paint and V to move. Where other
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
      else if (plain && !e.repeat && e.code === "KeyV" && now.onMove) now.onMove();
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [page]);
}
