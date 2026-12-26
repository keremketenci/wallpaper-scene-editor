import { useEffect, useRef, useState } from "react";
import { loadImage, pictureUrl, type Cut, type Item, type Point } from "@/lib/backend";

/** The picture of an item lies from left to right. Keep in step with `sprite` in items.rs. */
interface Sprite {
  start: Point;
  end: Point;
  /** Thickness in pixels of its picture. */
  height: number;
}

export const SPRITES: Record<string, Sprite | undefined> = {
  cigarette: { start: [20, 74], end: [1220, 74], height: 104 },
};

const loaded = new Map<string, HTMLImageElement>();

/** Loads the pictures of all items. Draw again when the returned value changes. */
export function useSprites(): number {
  const [count, setCount] = useState(loaded.size);
  useEffect(() => {
    for (const kind of Object.keys(SPRITES)) {
      if (loaded.has(kind)) continue;
      loadImage(pictureUrl(`item/${kind}`)).then(
        (image) => {
          loaded.set(kind, image);
          setCount(loaded.size);
        },
        () => {},
      );
    }
  }, []);
  return count;
}

/** How strong smoke is unless something else was chosen, like `SMOKE_OPACITY` in project.rs. */
const SMOKE_OPACITY = 0.6;

/** Smoke in a preview, in pixels of the character's picture. */
export interface Smoke {
  at: Point;
  /** How many of them one pixel of the screen has. */
  pixel: number;
  opacity: number;
}

/** Draws about what the smoke in Wallpaper Engine looks like; there it moves. */
export function drawSmoke(context: CanvasRenderingContext2D, { at: [x, y], pixel, opacity }: Smoke) {
  const [height, steps] = [33 * pixel, 24];
  context.save();
  context.translate(x, y);
  for (let i = 0; i < steps; i++) {
    const t = i / steps;
    const half = (3 + 4 * t) * pixel;
    const middle = Math.sin(t * 2.5) * 2 * pixel;
    const across = context.createLinearGradient(middle - half, 0, middle + half, 0);
    const strength = opacity * 0.8 * (1 - t);
    across.addColorStop(0, "rgb(200 204 207 / 0)");
    across.addColorStop(0.5, `rgb(200 204 207 / ${strength})`);
    across.addColorStop(1, "rgb(200 204 207 / 0)");
    context.fillStyle = across;
    context.fillRect(middle - half, -height * (t + 1 / steps), 2 * half, height / steps);
  }
  context.restore();
}

const radians = (degrees: number) => (degrees * Math.PI) / 180;

/** The other end, for a cigarette the burning tip. */
export function tipOf({ x, y, length, angle }: Item): Point {
  return [x + length * Math.cos(radians(angle)), y + length * Math.sin(radians(angle))];
}

/** Draws the items that are shown, in pixels of the character's picture, like `draw` in items.rs. */
export function drawItems(context: CanvasRenderingContext2D, items: Item[]) {
  for (const { kind, x, y, length, angle, thickness, on } of items) {
    const [sprite, image] = [SPRITES[kind], loaded.get(kind)];
    if (!on || !sprite || !image) continue;
    const scale = length / (sprite.end[0] - sprite.start[0]);
    context.save();
    context.imageSmoothingEnabled = true;
    context.imageSmoothingQuality = "high";
    context.translate(x, y);
    context.rotate(radians(angle));
    context.scale(scale, scale * thickness);
    context.drawImage(image, -sprite.start[0], -sprite.start[1]);
    context.restore();
  }
}

/** Distance of a point from the item, negative inside. */
function distance(item: Item, [px, py]: Point): number {
  const sprite = SPRITES[item.kind];
  if (!sprite) return Infinity;
  const [dx, dy] = [px - item.x, py - item.y];
  const [cos, sin] = [Math.cos(radians(item.angle)), Math.sin(radians(item.angle))];
  const along = Math.min(item.length, Math.max(0, dx * cos + dy * sin));
  const half = (sprite.height / 2) * (item.length / (sprite.end[0] - sprite.start[0])) * item.thickness;
  return Math.hypot(dx - along * cos, dy - along * sin) - half;
}

/** The part of the picture around the cigarette, or where the face is on most pictures: it is small there. */
export function closeUp(item: Item | undefined, picture: { width: number; height: number; center: number }) {
  const size = picture.height * 0.2;
  const [x, y] = item ? [item.x, item.y] : [picture.center, picture.height * 0.17];
  const left = Math.min(picture.width - size, Math.max(0, x - size / 2));
  return [left, Math.max(0, y - size / 2), size, size] as const;
}

type Grab = { what: "tip" } | { what: "turn" } | { what: "move"; dx: number; dy: number };

/** Always the same one, so the history sees that nothing changed. */
export const NO_ITEMS: Item[] = [];

/** Keeps everything at the same spot of the original picture after it was cut out differently. */
export function following(from: Cut, to: Cut) {
  const k = to.factor / from.factor;
  const at = ([x, y]: Point): Point => [
    (x / from.factor + from.crop[0] - to.crop[0]) * to.factor,
    (y / from.factor + from.crop[1] - to.crop[1]) * to.factor,
  ];
  return {
    items: (old: Item[]) =>
      old.map((i) => {
        const [x, y] = at([i.x, i.y]);
        return { ...i, x, y, length: i.length * k };
      }),
    tip: (old: Point | null) => old && at(old),
  };
}

/** The items of a character while its picture is open: what there is, and moving it with the mouse. */
export function useItems() {
  const [items, setItems] = useState(NO_ITEMS);
  /** Where smoke starts if the cigarette is part of the picture. */
  const [tip, setTip] = useState<Point | null>(null);
  const [inPicture, setInPicture] = useState(false);
  /** How strong the smoke is at first. */
  const [smoke, setSmoke] = useState(SMOKE_OPACITY);
  // Not a state: the mouse can move before React renders again
  const grab = useRef<Grab | null>(null);

  const load = (next: Item[], nextTip: Point | null, nextSmoke = SMOKE_OPACITY) => {
    setItems(next);
    setTip(nextTip);
    setSmoke(nextSmoke);
    setInPicture(nextTip !== null);
    grab.current = null;
  };
  const change = (part: Partial<Item>) => setItems(([first, ...rest]) => (first ? [{ ...first, ...part }, ...rest] : []));

  return {
    items,
    tip,
    inPicture,
    smoke,
    setSmoke,
    /** For the previews. `scale` is the size of the picture on the screen. */
    wisp: (scale: number | undefined): Smoke | null => {
      const item = items.find((i) => i.on && SPRITES[i.kind]);
      const at = inPicture ? tip : item && tipOf(item);
      return at && scale ? { at, pixel: 1 / scale, opacity: smoke } : null;
    },
    /** There is something to move. */
    there: inPicture || items.some((i) => i.on && SPRITES[i.kind]),
    load,
    clear: () => load(NO_ITEMS, null),
    restore: (old: { items: Item[]; tip: Point | null; inPicture: boolean; smoke: number }) => {
      load(old.items, old.tip, old.smoke);
      setInPicture(old.inPicture);
    },
    change,
    /** Starts near the face of a standing character. */
    add: (kind: string, { center, height }: { center: number; height: number }) =>
      load([{ kind, x: center, y: height * 0.17, length: height * 0.025, angle: 30, thickness: 1, on: true }], null),
    addSmoke: () => {
      load([], null);
      setInPicture(true);
    },
    follow: ({ items, tip }: ReturnType<typeof following>) => {
      setItems(items);
      setTip(tip);
    },
    /** For the PictureView. */
    drawing: (width: number, height: number, locked: boolean) => ({
      items,
      handles: true,
      marker: inPicture ? tip : null,
      onPress: (point: Point, zoom: number) => {
        const [x, y] = point;
        const outside = x < 0 || y < 0 || x >= width || y >= height;
        if (locked) return;
        if (inPicture) {
          if (outside) return;
          grab.current = { what: "tip" };
          setTip([Math.round(x), Math.round(y)]);
          return;
        }
        const item = items[0];
        if (!item) return;
        const [tx, ty] = tipOf(item);
        if (Math.hypot(x - tx, y - ty) < 16 / zoom) grab.current = { what: "turn" };
        else if (distance(item, point) < 8 / zoom) grab.current = { what: "move", dx: item.x - x, dy: item.y - y };
        else if (!outside) {
          grab.current = { what: "move", dx: 0, dy: 0 };
          change({ x, y });
        }
      },
      onDrag: ([x, y]: Point) => {
        const [cx, cy] = [Math.min(width, Math.max(0, x)), Math.min(height, Math.max(0, y))];
        const item = items[0];
        const now = grab.current;
        if (now?.what === "tip") setTip([Math.round(cx), Math.round(cy)]);
        if (!item) return;
        if (now?.what === "move") change({ x: cx + now.dx, y: cy + now.dy });
        if (now?.what === "turn") {
          const length = Math.hypot(x - item.x, y - item.y);
          if (length > 5) change({ length, angle: (Math.atan2(y - item.y, x - item.x) * 180) / Math.PI });
        }
      },
      onRelease: () => {
        grab.current = null;
      },
    }),
  };
}
