import { loadImage, pictureUrl, type Accessory, type Area, type Color, type Point } from "@/lib/backend";
import { drawLine } from "@/lib/brush";

/** The picture of a version without what can be taken off, each of these alone, what of the picture they take the
 * place of, and where their color can change. */
export interface Wardrobe {
  bare: HTMLImageElement;
  pictures: Map<number, HTMLImageElement>;
  instead: Map<number, HTMLImageElement>;
  painted: Map<number, HTMLImageElement>;
}

export async function loadWardrobe(key: string, accessories: Accessory[], revision: number): Promise<Wardrobe> {
  const load = async (what: string, all: Accessory[]) =>
    new Map(
      await Promise.all(
        all.map(async (a) => [a.id, await loadImage(pictureUrl(`${what}/${a.id}/${key}`, revision), true)] as const),
      ),
    );
  const [bare, pictures, instead, painted] = await Promise.all([
    loadImage(pictureUrl(`bare/${key}`, revision), true),
    load("accessory", accessories),
    load("instead", accessories.filter((a) => !a.fixed)),
    load("painted", accessories.filter((a) => a.paint)),
  ]);
  return { bare, pictures, instead, painted };
}

/** Left, top, width and height, like `place` in accessories.rs. */
export function placeOf({ area: [left, top, w, h], moved, scale }: Accessory): [number, number, number, number] {
  const more = (scale - 1) / 2;
  return [left + moved[0] - w * more, top + moved[1] - h * more, w * scale, h * scale];
}

/** What is put on, the one over all others last, like `in_order` in accessories.rs. */
export const inOrder = (accessories: Accessory[]): Accessory[] =>
  accessories.filter((a) => !a.fixed).sort((a, b) => (a.layer ?? 0) - (b.layer ?? 0));

/** Puts an accessory over the next one, or below the one before it. The list itself keeps its order. */
export function restacked(accessories: Accessory[], id: number, by: 1 | -1): Accessory[] {
  const order = inOrder(accessories).map((a) => a.id);
  const from = order.indexOf(id);
  const to = from + by;
  if (from < 0 || to < 0 || to >= order.length) return accessories;
  [order[from], order[to]] = [order[to], order[from]];
  const added = accessories.filter((a) => !a.fixed).every((a, i) => a.id === order[i]);
  return accessories.map(({ layer: _, ...a }) => {
    // Nothing to save if they lie as they were added
    const layer = added ? 0 : Math.max(0, order.indexOf(a.id));
    return layer ? { ...a, layer } : a;
  });
}

const light = (c: ArrayLike<number>) => 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];

/** Gives a part of a picture another color where `where` covers it, like `Paint::over` in accessories.rs. */
function recolor(
  context: CanvasRenderingContext2D,
  where: HTMLImageElement,
  { own, color }: { own: Color; color: Color },
  [left, top]: [number, number],
) {
  const far = Math.max(...own.map((n, i) => Math.abs(n - color[i])));
  const change = Math.min(1, Math.max(0, (far - 2) / 14));
  if (!change) return;
  const [w, h] = [where.naturalWidth, where.naturalHeight];
  const mask = document.createElement("canvas");
  [mask.width, mask.height] = [w, h];
  mask.getContext("2d")!.drawImage(where, 0, 0);
  const parts = mask.getContext("2d")!.getImageData(0, 0, w, h).data;
  const pixels = context.getImageData(left, top, w, h);
  const middle = Math.min(215, Math.max(40, light(own)));
  for (let i = 0; i < parts.length; i += 4) {
    const part = (parts[i + 3] / 255) * change;
    if (!part) continue;
    const now = light(pixels.data.subarray(i, i + 3));
    for (let c = 0; c < 3; c++) {
      const next =
        now < middle ? (color[c] * now) / middle : color[c] + (((255 - color[c]) * (now - middle)) / (255 - middle)) * 0.8;
      pixels.data[i + c] += (next - pixels.data[i + c]) * part;
    }
  }
  context.putImageData(pixels, left, top);
}

/** The picture with what is worn, in the colors of now. */
export function dressed({ bare, pictures, instead, painted }: Wardrobe, accessories: Accessory[]): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [bare.naturalWidth, bare.naturalHeight];
  const context = canvas.getContext("2d")!;
  context.imageSmoothingQuality = "high";
  context.drawImage(bare, 0, 0);
  // Like Patch::put in accessories.rs: what it takes the place of is gone, also where the accessory is empty
  const put = (picture: CanvasImageSource, a: Accessory) => {
    const gone = instead.get(a.id);
    if (gone) {
      context.globalCompositeOperation = "destination-out";
      context.drawImage(gone, ...placeOf(a));
      context.globalCompositeOperation = "lighter";
    }
    context.drawImage(picture, ...placeOf(a));
    context.globalCompositeOperation = "source-over";
  };
  for (const a of inOrder(accessories).filter((a) => a.on)) {
    const picture = pictures.get(a.id);
    const where = painted.get(a.id);
    if (!picture) continue;
    if (!a.paint || !where) {
      put(picture, a);
      continue;
    }
    const own = document.createElement("canvas");
    [own.width, own.height] = [picture.naturalWidth, picture.naturalHeight];
    const drawn = own.getContext("2d")!;
    drawn.drawImage(picture, 0, 0);
    recolor(drawn, where, a.paint, [0, 0]);
    put(own, a);
  }
  // They may be drawn on something that is put on, too
  for (const a of accessories.filter((a) => a.fixed)) {
    const where = painted.get(a.id);
    if (a.paint && where) recolor(context, where, a.paint, [a.area[0], a.area[1]]);
  }
  return canvas;
}

/** Steps that can be taken back. Each one is a picture, so not endlessly. */
const MOST = 12;
export const FOUND = "#facc15";
export const CHOSEN = "#22c55e";

const rgb = (color: string) => [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16));

/** A picture that is white where something was painted, in the color of a choice. */
export function paintedBefore(picture: HTMLImageElement): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [picture.naturalWidth, picture.naturalHeight];
  const context = canvas.getContext("2d")!;
  context.drawImage(picture, 0, 0);
  const pixels = context.getImageData(0, 0, canvas.width, canvas.height);
  const color = [...rgb(CHOSEN), 255];
  for (let i = 0; i < pixels.data.length; i += 4) pixels.data.set(pixels.data[i] > 127 ? color : [0, 0, 0, 0], i);
  context.putImageData(pixels, 0, 0);
  return canvas;
}

/** What was chosen on two pictures that were compared: things that differ, and what was painted by hand. */
export class Choice {
  /** Everything that differs, in one color. */
  readonly found = document.createElement("canvas");
  readonly chosen = document.createElement("canvas");
  /** The thing that a click would take. */
  readonly pointed = document.createElement("canvas");
  private pointedAt = "";
  private readonly context: CanvasRenderingContext2D;
  /** The number of the thing on every pixel, as they are on the first and on the second picture. 0 is the same in both. */
  private readonly things: Uint16Array[];
  private readonly spare = document.createElement("canvas");
  private past: HTMLCanvasElement[] = [];

  constructor(
    things: HTMLImageElement[],
    readonly width: number,
    readonly height: number,
  ) {
    for (const canvas of [this.found, this.chosen, this.pointed, this.spare]) [canvas.width, canvas.height] = [width, height];
    this.context = this.chosen.getContext("2d", { willReadFrequently: true })!;
    const context = this.found.getContext("2d", { willReadFrequently: true })!;
    this.things = things.map((picture) => {
      context.drawImage(picture, 0, 0);
      const { data } = context.getImageData(0, 0, width, height);
      return Uint16Array.from({ length: width * height }, (_, i) => data[i * 4] + 256 * data[i * 4 + 1]);
    });
    const pixels = context.createImageData(width, height);
    this.things[0].forEach((n, i) => n && pixels.data.set([...rgb(FOUND), 255], i * 4));
    context.putImageData(pixels, 0, 0);
  }

  get differs(): boolean {
    return this.things[0].some((n) => n > 0);
  }
  get canUndo(): boolean {
    return this.past.length > 0;
  }
  /** Begins with what was painted before. */
  start(chosen: HTMLCanvasElement) {
    this.context.drawImage(chosen, 0, 0);
  }
  /** Call it before a change. */
  remember() {
    const copy = document.createElement("canvas");
    [copy.width, copy.height] = [this.width, this.height];
    copy.getContext("2d")!.drawImage(this.chosen, 0, 0);
    this.past = [...this.past.slice(1 - MOST), copy];
  }
  undo() {
    const last = this.past.pop();
    if (!last) return;
    this.context.clearRect(0, 0, this.width, this.height);
    this.context.drawImage(last, 0, 0);
  }

  /** The thing at a point, or a little away from it: some are tiny. `other`: as on the second picture. */
  thingAt([x, y]: Point, reach: number, other: boolean): number {
    const things = this.things[Number(other)];
    let [best, closest] = [0, Infinity];
    const r = Math.ceil(Math.min(reach, 40));
    for (let py = Math.max(0, Math.floor(y) - r); py <= Math.min(this.height - 1, Math.floor(y) + r); py++) {
      for (let px = Math.max(0, Math.floor(x) - r); px <= Math.min(this.width - 1, Math.floor(x) + r); px++) {
        const n = things[py * this.width + px];
        const far = Math.hypot(px + 0.5 - x, py + 0.5 - y);
        if (n && far <= r + 1 && far < closest) [best, closest] = [n, far];
      }
    }
    return best;
  }
  /** Shows a thing in `pointed`, 0 for none. Returns if that is another one than before. */
  point(thing: number, other: boolean): boolean {
    const now = thing ? `${thing} ${other}` : "";
    if (now === this.pointedAt) return false;
    this.pointedAt = now;
    const context = this.pointed.getContext("2d")!;
    context.clearRect(0, 0, this.width, this.height);
    if (thing) this.color(context, thing, other, "#ffffff");
    return true;
  }
  private color(context: CanvasRenderingContext2D, thing: number, other: boolean, color: string | null) {
    const things = this.things[Number(other)];
    const pixels = context.getImageData(0, 0, this.width, this.height);
    const all = new Uint32Array(pixels.data.buffer);
    const [r, g, b] = rgb(color ?? "#000000");
    const value = new Uint32Array(new Uint8Array(color ? [r, g, b, 255] : [0, 0, 0, 0]).buffer)[0];
    for (let i = 0; i < things.length; i++) if (things[i] === thing) all[i] = value;
    context.putImageData(pixels, 0, 0);
  }
  /** Most of it was chosen. */
  has(thing: number, other: boolean): boolean {
    const things = this.things[Number(other)];
    const { data } = this.context.getImageData(0, 0, this.width, this.height);
    let [all, on] = [0, 0];
    for (let i = 0; i < things.length; i++) {
      if (things[i] !== thing) continue;
      all++;
      if (data[i * 4 + 3] > 127) on++;
    }
    return on > all / 2;
  }
  /** Takes a thing, or leaves it out. */
  take(thing: number, other: boolean, on: boolean) {
    this.color(this.context, thing, other, on ? CHOSEN : null);
  }
  /** `differing`: only what is not the same on both pictures. */
  draw(points: Point[], radius: number, erase: boolean, differing: boolean) {
    if (erase || !differing) {
      this.context.globalCompositeOperation = erase ? "destination-out" : "source-over";
      drawLine(this.context, points, 2 * radius, CHOSEN);
      this.context.globalCompositeOperation = "source-over";
      return;
    }
    // Only the part around the line, the pictures are large
    const [xs, ys] = [points.map((p) => p[0]), points.map((p) => p[1])];
    const [left, top] = [Math.min(...xs), Math.min(...ys)].map((n) => Math.max(0, Math.floor(n - radius - 2)));
    const w = Math.min(this.width, Math.ceil(Math.max(...xs) + radius + 2)) - left;
    const h = Math.min(this.height, Math.ceil(Math.max(...ys) + radius + 2)) - top;
    if (w <= 0 || h <= 0) return;
    const context = this.spare.getContext("2d")!;
    context.save();
    context.beginPath();
    context.rect(left, top, w, h);
    context.clip();
    context.clearRect(left, top, w, h);
    drawLine(context, points, 2 * radius, CHOSEN);
    context.globalCompositeOperation = "destination-in";
    context.drawImage(this.found, left, top, w, h, left, top, w, h);
    context.restore();
    this.context.drawImage(this.spare, left, top, w, h, left, top, w, h);
  }

  /** The part of the picture where something was chosen, with 255 for every pixel that was. Null if nothing was. */
  get marked(): { area: Area; pixels: Uint8Array } | null {
    const { width, height } = this;
    const all = new Uint32Array(this.context.getImageData(0, 0, width, height).data.buffer);
    // Strength is in the highest byte, the first bit of it is more than half
    const on = (i: number) => all[i] >>> 31 === 1;
    let [left, top, right, bottom] = [width, height, 0, 0];
    for (let y = 0, i = 0; y < height; y++) {
      for (let x = 0; x < width; x++, i++) {
        if (!on(i)) continue;
        if (x < left) left = x;
        if (x >= right) right = x + 1;
        if (y < top) top = y;
        bottom = y + 1;
      }
    }
    if (!right) return null;
    const area: Area = [left, top, right - left, bottom - top];
    const pixels = new Uint8Array(area[2] * area[3]);
    for (let y = top, n = 0; y < bottom; y++) for (let x = left; x < right; x++) pixels[n++] = on(y * width + x) ? 255 : 0;
    return { area, pixels };
  }
}

/** The picture with the part that the backend made. */
export class Result {
  readonly canvas = document.createElement("canvas");
  private readonly context: CanvasRenderingContext2D;

  constructor(private readonly picture: HTMLImageElement) {
    [this.canvas.width, this.canvas.height] = [picture.naturalWidth, picture.naturalHeight];
    this.context = this.canvas.getContext("2d")!;
    this.show(null);
  }

  /** null: the picture as it is. */
  show(part: ImageData | null, [left, top]: number[] = [0, 0]) {
    this.context.clearRect(0, 0, this.canvas.width, this.canvas.height);
    this.context.drawImage(this.picture, 0, 0);
    if (part) this.context.putImageData(part, left, top);
  }
}

/** Reads what `tryAccessory` returns: where it is, and the picture of that part. */
export function readPart(bytes: ArrayBuffer): { area: Area; part: ImageData } {
  const area = [...new Uint32Array(bytes, 0, 4)] as Area;
  return { area, part: new ImageData(new Uint8ClampedArray(bytes, 16), area[2], area[3]) };
}
