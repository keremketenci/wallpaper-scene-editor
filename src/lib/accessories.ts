import { loadImage, pictureUrl, type Accessory, type Color, type Point } from "@/lib/backend";
import { drawLine } from "@/lib/brush";

/** The picture of a version without what can be taken off, each of these alone, and where their color can change. */
export interface Wardrobe {
  bare: HTMLImageElement;
  pictures: Map<number, HTMLImageElement>;
  painted: Map<number, HTMLImageElement>;
}

export async function loadWardrobe(key: string, accessories: Accessory[], revision: number): Promise<Wardrobe> {
  const load = async (what: string, all: Accessory[]) =>
    new Map(
      await Promise.all(
        all.map(async (a) => [a.id, await loadImage(pictureUrl(`${what}/${a.id}/${key}`, revision), true)] as const),
      ),
    );
  const [bare, pictures, painted] = await Promise.all([
    loadImage(pictureUrl(`bare/${key}`, revision), true),
    load("accessory", accessories),
    load("painted", accessories.filter((a) => a.paint)),
  ]);
  return { bare, pictures, painted };
}

/** Left, top, width and height, like `place` in accessories.rs. */
export function placeOf({ area: [left, top, w, h], moved, scale }: Accessory): [number, number, number, number] {
  const more = (scale - 1) / 2;
  return [left + moved[0] - w * more, top + moved[1] - h * more, w * scale, h * scale];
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
export function dressed({ bare, pictures, painted }: Wardrobe, accessories: Accessory[]): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [bare.naturalWidth, bare.naturalHeight];
  const context = canvas.getContext("2d")!;
  context.imageSmoothingQuality = "high";
  context.drawImage(bare, 0, 0);
  for (const a of accessories.filter((a) => a.on && !a.fixed)) {
    const picture = pictures.get(a.id);
    const where = painted.get(a.id);
    if (!picture) continue;
    if (!a.paint || !where) {
      context.drawImage(picture, ...placeOf(a));
      continue;
    }
    const own = document.createElement("canvas");
    [own.width, own.height] = [picture.naturalWidth, picture.naturalHeight];
    const drawn = own.getContext("2d")!;
    drawn.drawImage(picture, 0, 0);
    recolor(drawn, where, a.paint, [0, 0]);
    context.drawImage(own, ...placeOf(a));
  }
  // They may be drawn on something that is put on, too
  for (const a of accessories.filter((a) => a.fixed)) {
    const where = painted.get(a.id);
    if (a.paint && where) recolor(context, where, a.paint, [a.area[0], a.area[1]]);
  }
  return canvas;
}

/** Left, top, width and height. */
export type Area = [number, number, number, number];

/** Steps that can be taken back. Each one is a picture, so not endlessly. */
const MOST = 12;
export const FOUND = "#facc15";
export const CHOSEN = "#22c55e";

/** What was chosen on two pictures that were compared: parts that differ, and what was painted by hand. */
export class Choice {
  /** Everything that differs, in one color. */
  readonly found = document.createElement("canvas");
  readonly chosen = document.createElement("canvas");
  private readonly context: CanvasRenderingContext2D;
  /** The number of the part of every pixel, 0 is the same in both. */
  private readonly parts: Uint8Array;
  private readonly spare = document.createElement("canvas");
  private past: HTMLCanvasElement[] = [];

  constructor(
    parts: HTMLImageElement,
    readonly width: number,
    readonly height: number,
  ) {
    for (const canvas of [this.found, this.chosen, this.spare]) [canvas.width, canvas.height] = [width, height];
    this.context = this.chosen.getContext("2d", { willReadFrequently: true })!;
    const context = this.found.getContext("2d")!;
    context.drawImage(parts, 0, 0);
    const pixels = context.getImageData(0, 0, width, height);
    this.parts = new Uint8Array(width * height);
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(FOUND.slice(i, i + 2), 16));
    for (let i = 0; i < this.parts.length; i++) {
      this.parts[i] = pixels.data[i * 4];
      pixels.data.set([r, g, b, this.parts[i] ? 255 : 0], i * 4);
    }
    context.putImageData(pixels, 0, 0);
  }

  get differs(): boolean {
    return this.parts.some((n) => n > 0);
  }
  get canUndo(): boolean {
    return this.past.length > 0;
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

  /** The part at a point, or a little away from it: some are tiny. */
  partAt([x, y]: Point, reach: number): number {
    let [best, closest] = [0, Infinity];
    const r = Math.ceil(Math.min(reach, 40));
    for (let py = Math.max(0, Math.floor(y) - r); py <= Math.min(this.height - 1, Math.floor(y) + r); py++) {
      for (let px = Math.max(0, Math.floor(x) - r); px <= Math.min(this.width - 1, Math.floor(x) + r); px++) {
        const n = this.parts[py * this.width + px];
        const far = Math.hypot(px + 0.5 - x, py + 0.5 - y);
        if (n && far <= r + 1 && far < closest) [best, closest] = [n, far];
      }
    }
    return best;
  }
  /** Adds a part, or takes it out if it was chosen. */
  toggle(part: number) {
    const pixels = this.context.getImageData(0, 0, this.width, this.height);
    let [all, on] = [0, 0];
    for (let i = 0; i < this.parts.length; i++) {
      if (this.parts[i] !== part) continue;
      all++;
      if (pixels.data[i * 4 + 3] > 127) on++;
    }
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(CHOSEN.slice(i, i + 2), 16));
    const color = on > all / 2 ? [0, 0, 0, 0] : [r, g, b, 255];
    for (let i = 0; i < this.parts.length; i++) if (this.parts[i] === part) pixels.data.set(color, i * 4);
    this.context.putImageData(pixels, 0, 0);
  }
  /** `differing`: only what is not the same on both pictures. Returns the area that may have changed. */
  draw(points: Point[], radius: number, erase: boolean, differing: boolean): Area | null {
    // Only the part around the line, the pictures are large
    const [xs, ys] = [points.map((p) => p[0]), points.map((p) => p[1])];
    const [left, top] = [Math.min(...xs), Math.min(...ys)].map((n) => Math.max(0, Math.floor(n - radius - 2)));
    const w = Math.min(this.width, Math.ceil(Math.max(...xs) + radius + 2)) - left;
    const h = Math.min(this.height, Math.ceil(Math.max(...ys) + radius + 2)) - top;
    if (w <= 0 || h <= 0) return null;
    if (erase || !differing) {
      this.context.globalCompositeOperation = erase ? "destination-out" : "source-over";
      drawLine(this.context, points, 2 * radius, CHOSEN);
      this.context.globalCompositeOperation = "source-over";
      return [left, top, w, h];
    }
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
    return [left, top, w, h];
  }

  get empty(): boolean {
    const { data } = this.context.getImageData(0, 0, this.width, this.height);
    for (let i = 3; i < data.length; i += 4) if (data[i] > 127) return false;
    return true;
  }
  /** A PNG, white where something was chosen. */
  async file(): Promise<number[]> {
    const canvas = document.createElement("canvas");
    [canvas.width, canvas.height] = [this.width, this.height];
    const context = canvas.getContext("2d")!;
    context.drawImage(this.chosen, 0, 0);
    context.globalCompositeOperation = "source-in";
    context.fillStyle = "#fff";
    context.fillRect(0, 0, this.width, this.height);
    context.globalCompositeOperation = "destination-over";
    context.fillStyle = "#000";
    context.fillRect(0, 0, this.width, this.height);
    const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, "image/png"));
    return [...new Uint8Array(await blob!.arrayBuffer())];
  }
}

/** What is chosen is cut out a little larger, like `cut` in accessories.rs. */
const GROWN = 7;
const AROUND = [0, 1, 2, 3, 4, 5, 6, 7].map((i) => [Math.cos((i * Math.PI) / 4), Math.sin((i * Math.PI) / 4)].map((n) => Math.round(n * GROWN)));

/**
 * The picture with the chosen parts of the second one, while something is painted: with the accessory if
 * the second picture has it, without it if not. It is quick, but the colors are not adjusted; `finish` puts
 * the real result in its place.
 */
export class Swapped {
  readonly canvas = document.createElement("canvas");
  private readonly context: CanvasRenderingContext2D;
  private readonly spare: CanvasRenderingContext2D;

  constructor(
    private readonly picture: HTMLImageElement,
    private readonly other: HTMLImageElement,
    private readonly choice: Choice,
  ) {
    const spare = document.createElement("canvas");
    for (const canvas of [this.canvas, spare]) [canvas.width, canvas.height] = [choice.width, choice.height];
    // The brush is on the processor too, and only small areas are copied
    this.context = this.canvas.getContext("2d", { willReadFrequently: true })!;
    this.spare = spare.getContext("2d", { willReadFrequently: true })!;
    this.context.drawImage(picture, 0, 0);
  }

  update(area: Area = [0, 0, this.choice.width, this.choice.height]) {
    const { width, height, chosen } = this.choice;
    const [x, y] = [Math.max(0, area[0] - GROWN), Math.max(0, area[1] - GROWN)];
    const w = Math.min(width, area[0] + area[2] + GROWN) - x;
    const h = Math.min(height, area[1] + area[3] + GROWN) - y;
    const here = [x, y, w, h, x, y, w, h] as const;
    const { context, spare } = this;
    for (const c of [context, spare]) {
      c.save();
      c.beginPath();
      c.rect(x, y, w, h);
      c.clip();
      c.clearRect(x, y, w, h);
    }
    for (const [dx, dy] of [[0, 0], ...AROUND]) spare.drawImage(chosen, x - dx, y - dy, w, h, x, y, w, h);
    context.drawImage(this.picture, ...here);
    context.globalCompositeOperation = "destination-out";
    context.drawImage(spare.canvas, ...here);
    spare.globalCompositeOperation = "source-in";
    spare.drawImage(this.other, ...here);
    context.globalCompositeOperation = "lighter";
    context.drawImage(spare.canvas, ...here);
    context.restore();
    spare.restore();
  }

  finish(result: HTMLImageElement) {
    this.context.clearRect(0, 0, this.canvas.width, this.canvas.height);
    this.context.drawImage(result, 0, 0);
  }
}
