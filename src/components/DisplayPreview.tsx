import { useEffect, useRef } from "react";
import type { Item, Movable, Place, Point } from "@/lib/backend";
import { startDrawing, useDrawing, useWheel } from "@/lib/canvas";
import {
  boxOf, drawParts, drawTrailOf, hiddenEnds, isMovable, partAt, react, placeFor, SIZES, useFonts,
  type Arrangement, type Box, type Part, type Song,
} from "@/lib/display";
import { drawItems, useSprites } from "@/lib/items";
import { SCREEN_H, SCREEN_W } from "@/lib/screen";
import { useSettings } from "@/settings/SettingsContext";

export interface Shown {
  image: HTMLImageElement;
  place: Place;
  items: Item[];
}

interface DisplayPreviewProps {
  character: Shown | null;
  shown: Arrangement;
  selected: Part;
  background: string;
  song: Song;
  disabled: boolean;
  onSelect: (part: Part) => void;
  onPlace: (part: Movable, place: Point) => void;
  onSize: (part: Movable, size: number) => void;
}

const MARGIN = 12;
/** Pixels of the window within which a part jumps to a line. */
const SNAP = 8;
/** How close to a corner a click has to be. */
const NEAR = 12;
const ARROWS: Record<string, Point> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
/** Where the arrow keys have another meaning. */
const OWN_ARROWS = "input, textarea, [role=slider], [role=listbox], [role=combobox], [role=dialog], [role=alertdialog]";

const middleOf = ([x, y, w, h]: Box): Point => [x + w / 2, y + h / 2];
const cornersOf = ([x, y, w, h]: Box): Point[] => [[x, y], [x + w, y], [x, y + h], [x + w, y + h]];

/** What the mouse is doing: moving a part, or pulling it from `fixed`, the point that stays. */
type Grab = { part: Movable; middle: Point } | { part: Movable; fixed: Point; away: number; size: number };

/**
 * The screen as the wallpaper shows it. A click chooses a part; it is dragged, and gets larger at its
 * corners or with the mouse wheel. The arrow keys move it by one pixel of the screen, with Shift by ten.
 */
export function DisplayPreview(props: DisplayPreviewProps) {
  const { character, shown, selected, background, song, disabled, onSelect, onPlace, onSize } = props;
  const { grid, gridColumns } = useSettings().settings;
  const canvas = useRef<HTMLCanvasElement>(null);
  useSprites();
  useFonts();
  const view = useRef({ zoom: 1, x: 0, y: 0 });
  const grab = useRef<Grab | null>(null);
  const lines = useRef<{ x: number | null; y: number | null }>({ x: null, y: null });
  const mouse = useRef<Point>([SCREEN_W / 2, SCREEN_H / 2]);
  const reaction = useRef<Point>([0, 0]);
  // Several mouse events can arrive before React renders again
  const latest = useRef(shown);
  latest.current = shown;

  const movable = isMovable(selected) ? selected : null;
  const box = movable && boxOf(shown, movable, song);

  const place = (part: Movable, to: Point) => {
    latest.current = { ...latest.current, places: { ...latest.current.places, [part]: to } };
    onPlace(part, to);
  };
  const resize = (part: Movable, size: number) => {
    latest.current = { ...latest.current, values: { ...latest.current.values, [SIZES[part]]: size } };
    onSize(part, size);
  };

  const redraw = useDrawing(canvas, () => {
    if (!canvas.current?.clientWidth) return;
    const { context, width: w, height: h } = startDrawing(canvas.current);
    const k = Math.min((w - 2 * MARGIN) / SCREEN_W, (h - 2 * MARGIN) / SCREEN_H);
    view.current = { zoom: k, x: (w - SCREEN_W * k) / 2, y: (h - SCREEN_H * k) / 2 };
    context.translate(view.current.x, view.current.y);
    context.scale(k, k);
    context.save();
    context.beginPath();
    context.rect(0, 0, SCREEN_W, SCREEN_H);
    context.clip();
    context.fillStyle = background;
    context.fillRect(0, 0, SCREEN_W, SCREEN_H);
    if (grid) {
      context.strokeStyle = "rgb(128 128 128 / 0.4)";
      context.lineWidth = 1 / k;
      context.beginPath();
      const square = SCREEN_W / gridColumns;
      for (let d = 0; d < SCREEN_W / 2; d += square) {
        for (const x of [SCREEN_W / 2 - d, SCREEN_W / 2 + d]) {
          context.moveTo(x, 0);
          context.lineTo(x, SCREEN_H);
        }
        for (const y of [SCREEN_H / 2 - d, SCREEN_H / 2 + d]) {
          context.moveTo(0, y);
          context.lineTo(SCREEN_W, y);
        }
      }
      context.stroke();
    }
    drawParts(context, shown, true, song);
    if (character) {
      const { image, place: at, items } = character;
      const [pw, ph] = [image.width * at.scale, image.height * at.scale];
      const [left, top] = [at.x - pw / 2, SCREEN_H - at.y - ph / 2];
      const [dx, dy] = hiddenEnds(reaction.current, [left, top, pw, ph]);
      context.save();
      context.translate(left + dx, top + dy);
      context.scale(at.scale, at.scale);
      context.drawImage(image, 0, 0);
      drawItems(context, items);
      context.restore();
    }
    drawParts(context, shown, false, song);
    if (selected === "trail") drawTrailOf(context, shown);
    context.strokeStyle = "#22c55e";
    context.lineWidth = 2 / k;
    context.beginPath();
    const { x, y } = lines.current;
    if (x !== null) {
      context.moveTo(x, 0);
      context.lineTo(x, SCREEN_H);
    }
    if (y !== null) {
      context.moveTo(0, y);
      context.lineTo(SCREEN_W, y);
    }
    context.stroke();
    context.restore();
    if (!box) return;
    for (const [color, dashes] of [["#000", []], ["#38bdf8", [5 / k, 4 / k]]] as const) {
      context.setLineDash(dashes);
      context.lineWidth = 1.5 / k;
      context.strokeStyle = color;
      context.strokeRect(...box);
    }
    context.setLineDash([]);
    for (const [cx, cy] of cornersOf(box)) {
      const s = 9 / k;
      context.fillStyle = "#38bdf8";
      context.fillRect(cx - s / 2, cy - s / 2, s, s);
      context.strokeRect(cx - s / 2, cy - s / 2, s, s);
    }
  });

  // The character reacts to the mouse while the settings for that are open
  const reacts = selected === "reaction";
  useEffect(() => {
    reaction.current = [0, 0];
    if (!reacts) return;
    let frame = 0;
    let last = performance.now();
    const next = (now: number) => {
      reaction.current = react(reaction.current, mouse.current, latest.current, (now - last) / 1000);
      last = now;
      if (canvas.current?.clientWidth) redraw();
      frame = requestAnimationFrame(next);
    };
    frame = requestAnimationFrame(next);
    return () => cancelAnimationFrame(frame);
  }, [reacts, redraw]);

  // The clock goes on
  useEffect(() => {
    const timer = setInterval(redraw, 1000);
    return () => clearInterval(timer);
  }, [redraw]);

  /** Pixels of the screen under the mouse. */
  const pointOf = (e: { nativeEvent: MouseEvent }): Point => {
    const { zoom, x, y } = view.current;
    return [(e.nativeEvent.offsetX - x) / zoom, (e.nativeEvent.offsetY - y) / zoom];
  };
  const cornerAt = ([x, y]: Point) =>
    box ? cornersOf(box).find((c) => Math.hypot(c[0] - x, c[1] - y) < NEAR / view.current.zoom) : undefined;

  /** Jumps to the middle of the screen and of the other parts. */
  const snapped = (part: Movable, [x, y]: Point): Point => {
    lines.current = { x: null, y: null };
    if (!grid) return [x, y];
    const others = (Object.keys(SIZES) as Movable[]).flatMap((other) => {
      const at = other !== part && boxOf(latest.current, other, song);
      return at ? [middleOf(at)] : [];
    });
    const jump = (n: number, stops: number[]) => {
      const near = stops.filter((s) => Math.abs(s - n) < SNAP / view.current.zoom);
      return near.length ? near.reduce((a, b) => (Math.abs(a - n) <= Math.abs(b - n) ? a : b)) : null;
    };
    lines.current = {
      x: jump(x, [SCREEN_W / 2, ...others.map((o) => o[0])]),
      y: jump(y, [SCREEN_H / 2, ...others.map((o) => o[1])]),
    };
    return [lines.current.x ?? x, lines.current.y ?? y];
  };

  useWheel(canvas, (e) => {
    if (!movable || !box || disabled) return;
    const size = Number(latest.current.values[SIZES[movable]]);
    resize(movable, size - Math.sign(e.deltaY) * 0.05);
  });

  const onKey = useRef<(e: KeyboardEvent) => void>(() => {});
  onKey.current = (e) => {
    const way = ARROWS[e.key];
    if (!way || !movable || disabled || e.defaultPrevented || e.ctrlKey || e.altKey || e.metaKey) return;
    // The other pages stay alive while they are hidden
    if (!canvas.current?.clientWidth || (e.target instanceof Element && e.target.closest(OWN_ARROWS))) return;
    const at = latest.current.places[movable];
    if (!at || !box) return;
    e.preventDefault();
    const step = e.shiftKey ? 10 : 1;
    const inside = (n: number, end: number) => Math.min(end, Math.max(0, n));
    place(movable, [inside(at[0] + way[0] * step, SCREEN_W), inside(at[1] - way[1] * step, SCREEN_H)]);
  };
  useEffect(() => {
    const listener = (e: KeyboardEvent) => onKey.current(e);
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);

  const release = () => {
    grab.current = null;
    lines.current = { x: null, y: null };
    redraw();
  };

  return (
    <canvas
      ref={canvas}
      className="absolute inset-0 size-full touch-none"
      onPointerDown={(e) => {
        if (disabled || e.button !== 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        const point = pointOf(e);
        const corner = cornerAt(point);
        if (corner && movable && box) {
          const fixed: Point = movable === "media" ? opposite(box, shown.places.media!) : middleOf(box);
          const away = Math.hypot(corner[0] - fixed[0], corner[1] - fixed[1]);
          if (away > 1) grab.current = { part: movable, fixed, away, size: Number(shown.values[SIZES[movable]]) };
          return;
        }
        const part = partAt(shown, point, song);
        if (!part) return;
        if (part !== selected) onSelect(part);
        grab.current = { part, middle: middleOf(boxOf(shown, part, song)!) };
      }}
      onPointerMove={(e) => {
        const now = grab.current;
        const point = pointOf(e);
        mouse.current = point;
        if (!now || !(e.buttons & 1)) {
          e.currentTarget.style.cursor = cornerAt(point) ? "nwse-resize" : partAt(shown, point, song) ? "move" : "";
          return;
        }
        if ("fixed" in now) {
          const away = Math.hypot(point[0] - now.fixed[0], point[1] - now.fixed[1]);
          return resize(now.part, (now.size * away) / now.away);
        }
        const { zoom } = view.current;
        now.middle = [now.middle[0] + e.movementX / zoom, now.middle[1] + e.movementY / zoom];
        const at = boxOf(latest.current, now.part, song);
        if (at) place(now.part, placeFor(now.part, snapped(now.part, now.middle), at));
      }}
      onPointerUp={release}
      onPointerCancel={release}
      onPointerLeave={() => {
        mouse.current = [SCREEN_W / 2, SCREEN_H / 2];
      }}
    />
  );
}

/** The corner of the card that stays when its size changes. */
function opposite([x, y, w, h]: Box, [px, py]: Point): Point {
  return [px > SCREEN_W / 2 ? x + w : x, py > SCREEN_H / 2 ? y : y + h];
}
