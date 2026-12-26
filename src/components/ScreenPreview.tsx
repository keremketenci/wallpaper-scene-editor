import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import type { Item, Place } from "@/lib/backend";
import { startDrawing, useDrawing, useWheel } from "@/lib/canvas";
import { arrangementOf, boxOf } from "@/lib/display";
import { drawItems, drawSmoke, type Smoke, useSprites } from "@/lib/items";
import { centered, SCREEN_H, SCREEN_W, zoomed } from "@/lib/screen";
import { useProject } from "@/project/ProjectContext";
import { useSettings } from "@/settings/SettingsContext";

interface ScreenPreviewProps {
  image: CanvasImageSource | null;
  width: number;
  height: number;
  /** Column of the centre of visual mass. */
  center: number;
  place: Place | null;
  /** Drawn over the picture, in its pixels. */
  items?: Item[];
  smoke?: Smoke | null;
  background: string;
  /** Without the clock and other things on the screen. */
  plain?: boolean;
  onPlace: (place: Place) => void;
}

const MARGIN = 12;
/** Pixels of the window within which a dragged character jumps to the middle. */
const SNAP = 8;
/** Right and up. */
const ARROWS: Record<string, [number, number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, 1],
  ArrowDown: [0, -1],
};
/** Where the arrow keys have another meaning. */
const OWN_ARROWS = "input:not([type=checkbox]), textarea, [role=listbox], [role=dialog], [role=alertdialog]";

/**
 * Small copy of the screen. The character can be dragged; the mouse wheel changes its size. With
 * the grid, its centre jumps to the middle of the screen when it comes close. The arrow keys move it
 * by one pixel of the screen, with Shift by ten, and never jump.
 */
export function ScreenPreview(props: ScreenPreviewProps) {
  const { image, width, height, center, place, items, smoke, background, plain = false, onPlace } = props;
  const { t } = useTranslation();
  const { grid, gridColumns } = useSettings().settings;
  const { overview } = useProject();
  const others = !plain && overview ? arrangementOf(overview.display) : null;
  const canvas = useRef<HTMLCanvasElement>(null);
  useSprites();
  const zoom = useRef(1);
  // Several mouse events can arrive before React renders again
  const latest = useRef(place);
  latest.current = place;
  // Where the mouse has dragged the character to, before it jumps to the middle
  const dragged = useRef(place);
  const move = (next: Place) => {
    latest.current = next;
    onPlace(next);
  };

  useDrawing(canvas, () => {
    if (!canvas.current || !canvas.current.clientWidth) return;
    const { context, width: w, height: h } = startDrawing(canvas.current);
    const k = Math.min((w - 2 * MARGIN) / SCREEN_W, (h - 2 * MARGIN) / SCREEN_H);
    zoom.current = k;
    context.translate((w - SCREEN_W * k) / 2, (h - SCREEN_H * k) / 2);
    context.scale(k, k);
    context.beginPath();
    context.rect(0, 0, SCREEN_W, SCREEN_H);
    context.clip();
    context.fillStyle = background;
    context.fillRect(0, 0, SCREEN_W, SCREEN_H);
    context.setLineDash([]);
    const line = (x0: number, y0: number, x1: number, y1: number) => {
      context.beginPath();
      context.moveTo(x0, y0);
      context.lineTo(x1, y1);
      context.stroke();
    };
    if (grid) {
      context.strokeStyle = "rgb(128 128 128 / 0.4)";
      context.lineWidth = 1 / k;
      const square = SCREEN_W / gridColumns;
      for (let d = square; d < SCREEN_W / 2; d += square) {
        for (const x of [SCREEN_W / 2 - d, SCREEN_W / 2 + d]) line(x, 0, x, SCREEN_H);
        for (const y of [SCREEN_H / 2 - d, SCREEN_H / 2 + d]) line(0, y, SCREEN_W, y);
      }
    }
    if (image && place) {
      const [pw, ph] = [width * place.scale, height * place.scale];
      context.drawImage(image, place.x - pw / 2, SCREEN_H - place.y - ph / 2, pw, ph);
      if (items?.length || smoke) {
        context.save();
        context.translate(place.x - pw / 2, SCREEN_H - place.y - ph / 2);
        context.scale(place.scale, place.scale);
        drawItems(context, items ?? []);
        if (smoke) drawSmoke(context, smoke);
        context.restore();
      }
    }
    if (grid) {
      // The middle of the screen, over the character
      const off = place ? place.x - centered(place, width, center).x : 0;
      const hit = place !== null && Math.abs(off) < 0.5;
      context.lineWidth = (hit ? 2 : 1) / k;
      context.strokeStyle = hit ? "#22c55e" : "#f97316";
      line(SCREEN_W / 2, 0, SCREEN_W / 2, SCREEN_H);
      line(0, SCREEN_H / 2, SCREEN_W, SCREEN_H / 2);
      if (place && !hit) {
        // The middle of the character
        context.strokeStyle = "#38bdf8";
        context.setLineDash([6 / k, 4 / k]);
        line(SCREEN_W / 2 + off, 0, SCREEN_W / 2 + off, SCREEN_H);
      }
    }
    context.strokeStyle = context.fillStyle = "#8fa8a4";
    context.lineWidth = 1 / k;
    context.setLineDash([4 / k, 3 / k]);
    context.font = `${11 / k}px "Geist Variable", sans-serif`;
    context.textAlign = "center";
    context.textBaseline = "middle";
    for (const name of ["clock", "media", "heart"] as const) {
      const box = others && boxOf(others, name, ["", ""]);
      if (!box) continue;
      context.strokeRect(...box);
      context.fillText(t(`display.${name}`), box[0] + box[2] / 2, box[1] + box[3] / 2);
    }
  });

  useWheel(canvas, (e) => {
    if (latest.current) move(zoomed(latest.current, Math.exp(-e.deltaY * 0.0002)));
  });

  const onKey = useRef<(e: KeyboardEvent) => void>(() => {});
  onKey.current = (e) => {
    const way = ARROWS[e.key];
    const p = latest.current;
    if (!way || !p || e.defaultPrevented || e.ctrlKey || e.altKey || e.metaKey) return;
    // The other pages stay alive while they are hidden
    if (!canvas.current?.clientWidth || (e.target instanceof Element && e.target.closest(OWN_ARROWS))) return;
    e.preventDefault();
    const step = e.shiftKey ? 10 : 1;
    move({ ...p, x: p.x + way[0] * step, y: p.y + way[1] * step });
  };
  useEffect(() => {
    // On the window, so the picture does not have to be clicked first
    const listener = (e: KeyboardEvent) => onKey.current(e);
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);

  return (
    <canvas
      ref={canvas}
      className={`absolute inset-0 size-full touch-none ${place ? "cursor-move" : ""}`}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        dragged.current = latest.current;
      }}
      onPointerMove={(e) => {
        const p = dragged.current;
        if (!(e.buttons & 1) || !p || !latest.current) return;
        const next = {
          x: p.x + e.movementX / zoom.current,
          y: p.y - e.movementY / zoom.current,
          scale: latest.current.scale,
        };
        dragged.current = next;
        const middle = centered(next, width, center);
        move(grid && Math.abs(next.x - middle.x) < SNAP / zoom.current ? middle : next);
      }}
    />
  );
}
