import type { Eye, Motion, Point } from "@/lib/backend";
import { drawLine } from "@/lib/brush";
import fragment from "../../src-tauri/src/motion/character_motion.frag?raw";
import { createMotion, type MotionState, type Wanted } from "../../src-tauri/src/motion/motion_state.js";

/** What the effect reads has half the size of the picture, see PART in motion.rs. */
const PART = 2;
/** See motion.rs. */
const [SOFT, FREE, HOLD, ROOM] = [0.03, 0.09, 0.06, 0.23];

const torsoOf = ({ neck, waist }: Motion) => Math.max(Math.hypot(...minus(neck, waist)), 1);
/** The empty edge around a moving picture, in pixels. */
export const roomOf = (motion: Motion) => Math.ceil(torsoOf(motion) * ROOM);
/** `cut_edges` in motion.rs: where the picture cuts through the character. */
function cutEdges(motion: Motion, { data, width, height }: ImageData): number[] {
  const cut = (length: number, at: (n: number) => number) => {
    let filled = 0;
    for (let n = 0; n < length; n++) if (data[at(n) * 4 + 3] > 128) filled++;
    return filled > torsoOf(motion) * 0.08 ? 1 : 0;
  };
  return [
    cut(height, (y) => y * width),
    cut(width, (x) => x),
    cut(height, (y) => y * width + width - 1),
    cut(width, (x) => (height - 1) * width + x),
  ];
}

const minus = (a: Point, b: Point): Point => [a[0] - b[0], a[1] - b[1]];
const dot = (a: Point, b: Point) => a[0] * b[0] + a[1] * b[1];

/** The direction of the line across the chest, see `across` in motion.rs. */
export function chestAxis({ neck, waist, angle }: Motion): Point {
  if (angle != null) return [Math.cos(angle), Math.sin(angle)];
  const [x, y] = minus(neck, waist);
  const length = Math.max(1, Math.hypot(x, y));
  return [-y / length, x / length];
}

/** Knees and hips. Without points of their own they are on the way from the feet to the waist, as in motion.rs. */
export function jointsOf({ feet, waist, knees, hips }: Motion): [Point, Point] {
  const on = (end: Point, part: number): Point => [0, 1].map((i) => feet[i] + (end[i] - feet[i]) * part) as Point;
  const high = hips ?? on(waist, 0.88);
  return [knees ?? on(high, 0.57), high];
}

/** Where the neck probably meets the head: on the way to the eyes, or straight up. */
export function guessHead({ neck, waist, eyes }: Motion): Point {
  const points = eyes.flatMap((e) => e.corners);
  const middle = (of: number) => points.reduce((sum, p) => sum + p[of], 0) / points.length;
  const way = points.length ? minus([middle(0), middle(1)], neck).map((n) => n * 0.38) : minus(neck, waist).map((n) => n * 0.2);
  return [Math.round(neck[0] + way[0]), Math.round(neck[1] + way[1])];
}

/** Which part of the picture is filled in every row. */
function rows(picture: ImageData) {
  const { width, height, data } = picture;
  const found: { left: number; right: number; middle: number }[] = [];
  for (let y = 0; y < height; y++) {
    let [left, right, sum, count] = [-1, -1, 0, 0];
    for (let x = 0; x < width; x++) {
      if (data[(y * width + x) * 4 + 3] < 128) continue;
      if (left < 0) left = x;
      right = x;
      sum += x;
      count++;
    }
    found.push({ left, right, middle: count ? sum / count : -1 });
  }
  return found;
}

export function pixelsOf(image: HTMLImageElement): ImageData {
  const canvas = document.createElement("canvas");
  canvas.width = image.naturalWidth;
  canvas.height = image.naturalHeight;
  const context = canvas.getContext("2d", { willReadFrequently: true })!;
  context.drawImage(image, 0, 0);
  return context.getImageData(0, 0, canvas.width, canvas.height);
}

/** A first guess for a standing character; everything can be dragged to its place. */
export function guess(picture: ImageData): Motion {
  const all = rows(picture);
  const top = Math.max(all.findIndex((r) => r.left >= 0), 0);
  const bottom = Math.max(all.map((r) => r.left >= 0).lastIndexOf(true), top + 1);
  const at = (part: number): Point => {
    const y = Math.round(top + (bottom - top) * part);
    return [all[y].middle >= 0 ? Math.round(all[y].middle) : picture.width / 2, y];
  };
  const chest = at(0.27);
  const row = all[chest[1]];
  return {
    on: true,
    feet: at(0.98),
    waist: at(0.39),
    chest,
    width: Math.max(20, Math.round((row.right - row.left) * 0.3)),
    neck: at(0.2),
    sway: { strength: 1, speed: 1 },
    legs: { strength: 1, speed: 1 },
    breathing: { strength: 1, speed: 1 },
    steady: false,
    hair: null,
    eyes: [],
    blink: { speed: 1, pause: 1, lash: 0.38 },
  };
}

/** Both eyes next to each other in the middle of the head. */
export function guessEye(motion: Motion, second: boolean): Eye {
  const torso = Math.hypot(...minus(motion.neck, motion.waist));
  const first = motion.eyes[0];
  if (second && first) {
    const [a, b] = first.corners;
    const by = minus(b, a).map((n) => n * 1.7) as Point;
    const move = ([x, y]: Point): Point => [x + by[0], y + by[1]];
    return { corners: [move(a), move(b)], top: move(first.top), bottom: move(first.bottom) };
  }
  const [x, y] = [motion.neck[0], motion.neck[1] - torso * 0.5];
  const half = torso * 0.08;
  return {
    corners: [[x - half * 2.2, y], [x - half * 0.2, y]],
    top: [x - half * 1.2, y - half * 0.4],
    bottom: [x - half * 1.2, y + half * 0.4],
  };
}

/** Where hair grows, as long as nobody moved the point. */
export const guessHairTop = (motion: Motion): Point => {
  const torso = Math.hypot(...minus(motion.neck, motion.waist));
  return [motion.neck[0], Math.max(0, Math.round(motion.neck[1] - torso * 0.8))];
};

/** Direction from the first to the second corner and "down" for this eye, sorted like in motion.rs. */
function axes(eye: Eye) {
  let [a, b] = eye.corners;
  const turned = ([p, q]: [Point, Point]) => {
    const line = minus(q, p);
    const width = Math.max(1, Math.hypot(...line));
    const right: Point = [line[0] / width, line[1] / width];
    return { width, right, down: [-right[1], right[0]] as Point };
  };
  let way = turned([a, b]);
  if (dot(minus(eye.bottom, eye.top), way.down) < 0) {
    [a, b] = [b, a];
    way = turned([a, b]);
  }
  return { a, b, ...way };
}

/** How far down a lid is at a part of the way between the corners, see `depth` in motion.rs. */
function depthOf(eye: Eye, lid: Point, along: number): number {
  const { a, width, right, down } = axes(eye);
  const from = minus(lid, a);
  const top = Math.min(0.8, Math.max(0.2, dot(from, right) / width));
  const away = (along - top) / (along < top ? top : 1 - top);
  return dot(from, down) * Math.max(0, 1 - away * away);
}

/** The line around an eye as the effect sees it: along the upper lid and back along the lower one. */
export function outline(eye: Eye): Point[] {
  const { a, width, right, down } = axes(eye);
  const steps = Array.from({ length: 21 }, (_, i) => i / 20);
  const [upper, lower] = [eye.top, eye.bottom].map((lid) =>
    steps.map((n): Point => {
      const depth = depthOf(eye, lid, n);
      return [a[0] + right[0] * n * width + down[0] * depth, a[1] + right[1] * n * width + down[1] * depth];
    }),
  );
  return [...upper, ...lower.reverse()];
}

type Color = [number, number, number];
type Tones = [Color, Color, Color];

/** The skin above and below an eye, each at three places. */
function tones(eye: Eye, { width: w, height: h, data }: ImageData): [Tones, Tones] {
  const { a, width, right, down } = axes(eye);
  const spots = (lid: Point, side: number, column: number): Color[] => {
    const found: Color[] = [];
    for (let i = 0; i <= 8; i++) {
      for (let k = 0; k <= 8; k++) {
        const along = column + 0.16 * (i / 4 - 1);
        const depth = depthOf(eye, lid, along) + side * width * (0.1 + 0.025 * k);
        const [x, y] = [0, 1].map((n) => Math.round(a[n] + right[n] * along * width + down[n] * depth));
        const at = (y * w + x) * 4;
        if (x < 0 || y < 0 || x >= w || y >= h || data[at + 3] <= 200) continue;
        found.push([data[at] / 255, data[at + 1] / 255, data[at + 2] / 255]);
      }
    }
    return found;
  };
  const usual = (all: Color[], place = 0.5): Color | null =>
    all.length ? ([0, 1, 2].map((n) => all.map((c) => c[n]).sort((p, q) => p - q)[Math.floor(all.length * place)]) as Color) : null;
  const columns = [0.15, 0.5, 0.85];
  const skin = usual(columns.flatMap((c) => spots(eye.bottom, 1, c))) ?? [0.85, 0.7, 0.63];
  const light = (c: Color) => (c[0] + c[1] + c[2]) / 3 + 0.01;
  const isSkin = (c: Color) => {
    const [p, q] = [light(c), light(skin)];
    const [tint, full] = [c.map((n) => n / p - 1), skin.map((n) => n / q - 1)];
    const much = Math.max(0.01, Math.hypot(...full));
    const part = tint.reduce((sum, n, i) => sum + n * full[i], 0) / much;
    const other = Math.hypot(...tint.map((n, i) => n - (full[i] / much) * part));
    return other < 0.1 && part > Math.max(much * 0.35, Math.min(much * 0.6, 0.11)) && part < much + 0.13 && p > q * 0.6 && p < q * 1.3;
  };
  return ([[eye.top, -1], [eye.bottom, 1]] as const).map(([lid, side]) => {
    const place = side < 0 ? 0.65 : 0.5;
    const all = columns.map((c) => spots(lid, side, c));
    if (side < 0 && !all.flat().some(isSkin)) return all.map((c) => usual(c, place) ?? skin);
    const only = all.map((c) => c.filter(isSkin));
    const row = usual(only.flat(), place) ?? skin;
    return only.map((c) => (c.length < 8 ? row : (usual(c, place) ?? row)));
  }) as [Tones, Tones];
}

/** Left, top, width and height of what changes when the eyes close, the same as `area` in lids.rs. */
function faceArea(eyes: Eye[], { width, height }: ImageData): [number, number, number, number] {
  const points = eyes.flatMap((e) => [...e.corners, e.top, e.bottom]);
  const room = Math.max(...eyes.map((e) => axes(e).width)) * 0.9;
  const [x, y, right, bottom] = [0, 1, 2, 3].map((i) => {
    const all = points.map((p) => p[i % 2]);
    const at = i < 2 ? Math.min(...all) - room : Math.max(...all) + room;
    return Math.min(i % 2 ? height : width, Math.max(0, Math.round(at)));
  });
  return [x, y, Math.max(1, right - x), Math.max(1, bottom - y)];
}

/** What is needed to fill in the face behind the eyes: the picture around them, without the painted hair. */
export function aroundEyes(eyes: Eye[], picture: ImageData, painted: Painted) {
  const area = faceArea(eyes, picture);
  const [left, top, width, height] = area;
  const hair = painted.pixels(...area).data;
  const part = new Uint8Array(width * height * 4);
  for (let y = 0; y < height; y++) {
    const from = ((top + y) * picture.width + left) * 4;
    part.set(picture.data.subarray(from, from + width * 4), y * width * 4);
  }
  for (let i = 3; i < part.length; i += 4) part[i] = Math.min(part[i], 255 - hair[i]);
  return { area, part };
}

export interface ClosedEyes {
  area: [number, number, number, number];
  lashes: { color: number[]; ends: number[] }[];
  face: ImageData;
}

/** What `closed_eyes` in commands.rs returns. */
export function closedEyes(area: ClosedEyes["area"], count: number, bytes: ArrayBuffer): ClosedEyes {
  const numbers = [...new Float32Array(bytes, 0, count * 7)];
  const lashes = [...Array(count).keys()].map((i) => ({ color: numbers.slice(i * 7, i * 7 + 3), ends: numbers.slice(i * 7 + 3, i * 7 + 7) }));
  return { area, lashes, face: new ImageData(new Uint8ClampedArray(bytes, count * 28), area[2], area[3]) };
}

export interface Line {
  erase: boolean;
  /** Only paints what has a color like the spots the line goes over, and no skin. Nothing on these eyes. */
  similar: boolean;
  eyes: Eye[];
  /** In pixels of the picture. */
  radius: number;
  points: Point[];
}

/** Tint and light of a color. Shadows and shine on hair keep its tint, but the darker, the less it can be told. */
class Shade {
  readonly light: number;
  private readonly tint: Color;
  constructor(r: number, g: number, b: number) {
    this.light = (r + g + b) / 3 + 1;
    this.tint = [r / this.light, g / this.light, b / this.light];
  }
  away({ light, tint }: Shade): number {
    const [r, g, b] = this.tint;
    const other = Math.hypot(r - tint[0], g - tint[1], b - tint[2]);
    return other * Math.min(1, this.light / 70, light / 70) * 2.6 + Math.abs(Math.log(this.light / light)) * 0.45;
  }
}

/** Added to what `judge` finds, up to 100, for a possible bright spot. */
const SHINE = 101;
const AROUND = Array.from({ length: 8 }, (_, i) => [Math.cos((i * Math.PI) / 4), Math.sin((i * Math.PI) / 4)]);

/**
 * Which pixels are the same thing as what a line was drawn on. A pixel counts if it is closer to the
 * colors under the middle of the brush than to skin.
 */
class Likeness {
  private readonly wanted: Shade[] = [];
  /** Those that did not come from others: where the line started. */
  private readonly starts: Shade[] = [];
  private readonly skin: Shade[];
  /** What is under the brush now, if it is something else, and for how long already. */
  private other: { shade: Shade; way: number } | null = null;
  private last: Point | null = null;
  private readonly radius: number;
  private readonly width: number;
  private readonly height: number;
  /** Every pixel is asked for many times while the brush moves. 0: not known yet, else 1 to 255. */
  private readonly known: Uint8Array;
  /** The same for colors, plus 1, see `judge`. */
  private readonly judged = new Uint8Array(1 << 18);
  /** How thick the dark lines around the strands may be. */
  private readonly edge: number;

  /** `pictures`: the picture, also blurred. */
  constructor(private readonly pictures: ImageData[], { points: [start], eyes, radius }: Line) {
    this.radius = radius;
    this.width = pictures[0].width;
    this.height = pictures[0].height;
    this.known = new Uint8Array(this.width * this.height);
    this.edge = Math.max(1, Math.round(this.height / 1100));
    const first = this.under(start);
    this.wanted.push(first);
    this.starts.push(first);
    const skin = eyes.flatMap((eye) => tones(eye, pictures[0]).flat());
    // Who starts on something that looks like skin wants to paint it
    this.skin = skin.map((c) => new Shade(c[0] * 255, c[1] * 255, c[2] * 255)).filter((c) => c.away(first) > 0.15);
  }

  /** The middle one of the colors there, so neither a line next to it nor a bright spot counts. */
  private under([px, py]: Point): Shade {
    const x = Math.min(this.width - 1, Math.max(0, Math.floor(px)));
    const y = Math.min(this.height - 1, Math.max(0, Math.floor(py)));
    const reach = Math.max(1, Math.round(Math.min(this.radius * 0.6, this.height / 350)));
    const [{ data }, blurred] = this.pictures;
    const found: [number, number][] = [];
    for (let j = Math.max(0, y - reach); j <= Math.min(this.height - 1, y + reach); j++) {
      for (let i = Math.max(0, x - reach); i <= Math.min(this.width - 1, x + reach); i++) {
        const at = (j * this.width + i) * 4;
        if (data[at + 3] > 127 && Math.hypot(i - x, j - y) <= reach) found.push([data[at] + data[at + 1] + data[at + 2], at]);
      }
    }
    found.sort((a, b) => a[0] - b[0]);
    const [from, at] = found.length ? [data, found[found.length >> 1][1]] : [blurred.data, (y * this.width + x) * 4];
    return new Shade(from[at], from[at + 1], from[at + 2]);
  }

  private nearest(all: Shade[], c: Shade): number {
    let best = 9;
    for (const other of all) best = Math.min(best, c.away(other));
    return best;
  }

  /**
   * Lighter and darker parts of the same strand are the same. Something else only counts if the brush
   * follows it for a while: not an earring on the way, but the hair if the line starts next to it.
   */
  learn(points: Point[]) {
    const before = this.wanted.length;
    for (const point of points) {
      const { last } = this;
      // Every piece of a line starts where the one before it ended
      if (last && point[0] === last[0] && point[1] === last[1]) continue;
      const c = this.under(point);
      const away = this.nearest(this.wanted, c);
      const known = away <= 0.12 || this.nearest(this.skin, c) < Math.min(away * 1.3, 0.25);
      // The dark lines between the strands would make black clothes hair as well
      const dark = this.starts.every((start) => c.light < start.light * 0.3);
      const close = !dark && away < 0.35 && this.nearest(this.starts, c) < 0.9;
      if (known || close) this.other = null;
      else if (this.other && last && c.away(this.other.shade) < 0.25) {
        this.other.way += Math.hypot(...minus(point, last));
      } else this.other = { shade: c, way: 0 };
      if (this.other && this.other.way > this.radius * 0.8) {
        this.starts.push(c);
        this.wanted.push(c);
        this.other = null;
      } else if (!known && close && this.wanted.length < 16) this.wanted.push(c);
      this.last = point;
    }
    if (this.wanted.length === before) return;
    this.known.fill(0);
    this.judged.fill(0);
  }

  /** How much a color belongs to it, from 0 to 1, and if it could be a bright spot on it. */
  private judge(red: number, green: number, blue: number): number {
    // Colors that are almost the same are only looked at once
    const key = ((red >> 2) << 12) | ((green >> 2) << 6) | (blue >> 2);
    if (this.judged[key]) return this.judged[key] - 1;
    const c = new Shade(red, green, blue);
    const [away, skin] = [this.nearest(this.wanted, c), this.nearest(this.skin, c)];
    const closer = 0.5 + ((skin - away) / (skin + away + 0.02)) * 4;
    const like = Math.min(1, Math.max(0, Math.min(closer, (0.95 - away) * 3)));
    const result = Math.round(like * 100) + (away < 1.15 ? SHINE : 0);
    this.judged[key] = result + 1;
    return result;
  }

  /** The color of a pixel in one of the pictures, from 0 to 1. */
  private like(pixel: number, { data } = this.pictures[0]): number {
    const at = pixel * 4;
    return data[at + 3] < 40 ? 0 : (this.judge(data[at], data[at + 1], data[at + 2]) % SHINE) / 100;
  }

  /** The color of a pixel or of what is around it, from 0 to 1. */
  private color(pixel: number): number {
    return Math.max(this.like(pixel), this.like(pixel, this.pictures[1]));
  }

  /** On a thin line between two strands: hair is on both sides of it. */
  private between(x: number, y: number): boolean {
    const hair = (dx: number, dy: number) => {
      for (const far of [2, 4, 6]) {
        const [i, j] = [Math.round(x + dx * this.edge * far), Math.round(y + dy * this.edge * far)];
        const inside = i >= 0 && j >= 0 && i < this.width && j < this.height;
        if (inside && this.like(j * this.width + i) > 0.5) return true;
      }
      return false;
    };
    return AROUND.slice(0, 4).some(([dx, dy]) => hair(dx, dy) && hair(-dx, -dy));
  }

  /** A bright spot on the hair, which looks like skin: hair is on almost all sides of it. */
  private surrounded(x: number, y: number): boolean {
    for (const far of [6, 14, 24]) {
      let missing = 0;
      for (const [dx, dy] of AROUND) {
        const [i, j] = [Math.round(x + dx * this.edge * far), Math.round(y + dy * this.edge * far)];
        const inside = i >= 0 && j >= 0 && i < this.width && j < this.height;
        if ((!inside || this.color(j * this.width + i) <= 0.5) && ++missing > 1) break;
      }
      if (missing < 2) return true;
    }
    return false;
  }

  /** How much a pixel belongs to it, from 0 to 1. */
  at(x: number, y: number): number {
    const pixel = y * this.width + x;
    if (!this.known[pixel]) this.known[pixel] = 1 + Math.round(this.find(x, y) * 254);
    return (this.known[pixel] - 1) / 254;
  }

  private find(x: number, y: number): number {
    const { data } = this.pictures[0];
    const at = (y * this.width + x) * 4;
    // Next to the hair, not on it. The effect takes the empty space along by itself
    if (data[at + 3] < 40) return 0;
    let own = this.like(y * this.width + x);
    if (own > 0.9) return own;
    const around = this.color(y * this.width + x);
    if (around > own && this.between(x, y)) own = around;
    if (own > 0.9) return own;
    if (this.judge(data[at], data[at + 1], data[at + 2]) >= SHINE && this.surrounded(x, y)) return 1;
    if (data[at] + data[at + 1] + data[at + 2] > 270) return own;
    // The dark line around a strand belongs to it
    let best = own;
    for (let j = Math.max(0, y - this.edge); j <= Math.min(this.height - 1, y + this.edge); j++) {
      for (let i = Math.max(0, x - this.edge); i <= Math.min(this.width - 1, x + this.edge); i++) {
        best = Math.max(best, this.like(j * this.width + i));
      }
    }
    return best;
  }
}

/** The painted hair: opaque where something was painted. */
export class Painted {
  readonly canvas = document.createElement("canvas");
  /** The same in color, to show it on the picture. */
  readonly tinted = document.createElement("canvas");
  private readonly context: CanvasRenderingContext2D;
  /** What it was when the picture was opened. */
  private readonly start = document.createElement("canvas");
  /** One line, before it is added. */
  private readonly single = document.createElement("canvas");
  private paint = "#22d3ee";
  /** The picture, also blurred, so that thin lines between strands count as hair. */
  private readonly colors: ImageData[];
  /** What the line that is drawn may paint. */
  private likeness: { line: Line; of: Likeness } | null = null;

  constructor(picture: ImageData, image: HTMLImageElement, saved: HTMLImageElement | null) {
    const { width, height } = picture;
    this.colors = ["none", `blur(${Math.max(2, height / 350)}px)`].map((filter) => {
      const canvas = document.createElement("canvas");
      canvas.width = width;
      canvas.height = height;
      const context = canvas.getContext("2d", { willReadFrequently: true })!;
      context.filter = filter;
      context.drawImage(image, 0, 0, width, height);
      return context.getImageData(0, 0, canvas.width, canvas.height);
    });
    for (const canvas of [this.canvas, this.tinted, this.start, this.single]) {
      canvas.width = width;
      canvas.height = height;
    }
    this.context = this.canvas.getContext("2d", { willReadFrequently: true })!;
    this.load(saved);
    this.redraw([]);
  }

  /** Starts from the hair in this picture. */
  load(saved: HTMLImageElement | null) {
    const context = this.start.getContext("2d", { willReadFrequently: true })!;
    context.clearRect(0, 0, this.start.width, this.start.height);
    if (!saved) return;
    context.drawImage(saved, 0, 0, this.start.width, this.start.height);
    const pixels = context.getImageData(0, 0, this.start.width, this.start.height);
    // White on black becomes white on nothing
    for (let i = 0; i < pixels.data.length; i += 4) {
      pixels.data[i + 3] = pixels.data[i];
      pixels.data[i] = pixels.data[i + 1] = pixels.data[i + 2] = 255;
    }
    context.putImageData(pixels, 0, 0);
  }

  redraw(lines: Line[]) {
    this.context.globalCompositeOperation = "source-over";
    this.context.clearRect(0, 0, this.canvas.width, this.canvas.height);
    this.context.drawImage(this.start, 0, 0);
    for (const line of lines) this.stroke(line, line.points);
    this.tint();
  }

  /** Draws a part of a line; one point makes a dot. */
  draw(line: Line, points: Point[]) {
    this.stroke(line, points);
    this.tint(this.around(line, points));
  }

  /** At the end of a line: what it learned on its way also counts for its beginning. */
  finish(line: Line) {
    if (line.similar && !line.erase) this.draw(line, line.points);
  }

  /** Left, top, width and height of everything a line may change. */
  private around(line: Line, points: Point[]): [number, number, number, number] {
    const reach = line.radius + 3;
    const [xs, ys] = [0, 1].map((i) => points.map((p) => p[i]));
    const x = Math.max(0, Math.floor(Math.min(...xs) - reach));
    const y = Math.max(0, Math.floor(Math.min(...ys) - reach));
    const w = Math.min(this.single.width, Math.ceil(Math.max(...xs) + reach)) - x;
    const h = Math.min(this.single.height, Math.ceil(Math.max(...ys) + reach)) - y;
    return [x, y, Math.max(0, w), Math.max(0, h)];
  }

  private stroke(line: Line, points: Point[]) {
    const { context } = this;
    context.globalCompositeOperation = line.erase ? "destination-out" : "source-over";
    if (!line.similar || line.erase) return drawLine(context, points, 2 * line.radius, "#fff");
    const single = this.single.getContext("2d", { willReadFrequently: true })!;
    const [x, y, w, h] = this.around(line, points);
    if (!w || !h) return;
    single.clearRect(x, y, w, h);
    drawLine(single, points, 2 * line.radius, "#fff");
    // Red eyes under red hair: the color alone does not tell them apart, and painted eyes do not close
    single.globalCompositeOperation = "destination-out";
    for (const eye of line.eyes) this.fillEye(single, eye, line.points[0]);
    single.globalCompositeOperation = "source-over";
    const drawn = single.getImageData(x, y, w, h);
    if (this.likeness?.line !== line) this.likeness = { line, of: new Likeness(this.colors, line) };
    const { of } = this.likeness;
    of.learn(points);
    for (let j = 0; j < h; j++) {
      for (let i = 0; i < w; i++) {
        const at = (j * w + i) * 4 + 3;
        if (drawn.data[at]) drawn.data[at] *= of.at(x + i, y + j);
      }
    }
    single.putImageData(drawn, x, y);
    context.drawImage(this.single, x, y, w, h, x, y, w, h);
  }

  /** Fills an open eye, but not if the line starts on it: then it paints a strand in front of the eye. */
  private fillEye(context: CanvasRenderingContext2D, eye: Eye, start: Point) {
    const shape = new Path2D();
    for (const p of outline(eye)) shape.lineTo(...p);
    shape.closePath();
    if (context.isPointInPath(shape, ...start)) return;
    context.fill(shape);
  }

  /** Shows the painted hair in another color. */
  setPaint(color: string) {
    if (color === this.paint) return;
    this.paint = color;
    this.tint();
  }

  /** The middle color of the painted hair, `null` if there is none. */
  color(): [number, number, number] | null {
    const { data } = this.context.getImageData(0, 0, this.canvas.width, this.canvas.height);
    const sum = [0, 0, 0];
    let count = 0;
    for (let i = 0; i < data.length; i += 28) {
      if (data[i + 3] < 128) continue;
      for (const c of [0, 1, 2]) sum[c] += this.colors[0].data[i + c];
      count++;
    }
    return count ? (sum.map((n) => n / count) as [number, number, number]) : null;
  }

  private tint([x, y, w, h] = [0, 0, this.canvas.width, this.canvas.height]) {
    if (!w || !h) return;
    const context = this.tinted.getContext("2d")!;
    context.save();
    context.beginPath();
    context.rect(x, y, w, h);
    context.clip();
    context.clearRect(x, y, w, h);
    context.drawImage(this.canvas, x, y, w, h, x, y, w, h);
    context.globalCompositeOperation = "source-in";
    context.fillStyle = this.paint;
    context.fillRect(x, y, w, h);
    context.restore();
  }

  /** From `top` to the tips, without the very last hair. 0 if nothing is painted. */
  length(top: Point): number {
    const { width, height } = this.canvas;
    const { data } = this.context.getImageData(0, 0, width, height);
    const far: number[] = [];
    for (let y = 0; y < height; y += 6) {
      for (let x = 0; x < width; x += 6) {
        if (data[(y * width + x) * 4 + 3] > 128) far.push(Math.hypot(x - top[0], y - top[1]));
      }
    }
    far.sort((a, b) => a - b);
    return far.length ? Math.round(far[Math.floor(far.length * 0.98)]) : 0;
  }

  /** A part of what is painted; how much of it is in the alpha channel. */
  pixels(x: number, y: number, width: number, height: number): ImageData {
    return this.context.getImageData(x, y, width, height);
  }

  /** What the effect reads, the same as `mask` in motion.rs. */
  mask(motion: Motion, picture: ImageData): ImageData {
    const [width, height] = [picture.width, picture.height].map((n) => Math.ceil(n / PART));
    const surface = () => {
      const canvas = document.createElement("canvas");
      canvas.width = width;
      canvas.height = height;
      const context = canvas.getContext("2d", { willReadFrequently: true })!;
      context.fillRect(0, 0, width, height);
      return context;
    };
    const hair = surface();
    hair.drawImage(this.canvas, 0, 0, width, height);
    const mask = hair.getImageData(0, 0, width, height);
    const near = new ImageData(width, height);
    for (let i = 0; i < width * height; i++) {
      const x = Math.min((i % width) * PART, picture.width - 1);
      const y = Math.min(Math.floor(i / width) * PART, picture.height - 1);
      near.data.fill((picture.data[(y * picture.width + x) * 4 + 3] * (255 - mask.data[i * 4])) / 255, i * 4, i * 4 + 3);
      near.data[i * 4 + 3] = 255;
    }
    const body = surface();
    body.putImageData(near, 0, 0);
    const blur = (image: HTMLCanvasElement, part: number) => {
      const context = surface();
      context.filter = `blur(${Math.max(0.5, (torsoOf(motion) * part) / PART)}px)`;
      context.drawImage(image, 0, 0);
      return context.getImageData(0, 0, width, height).data;
    };
    const [soft, free, close] = [blur(hair.canvas, SOFT), blur(hair.canvas, FREE), blur(body.canvas, HOLD)];
    for (let i = 0; i < mask.data.length; i += 4) {
      const hold = Math.min((close[i] / 255) * 2, 1);
      const moves = Math.min((soft[i] / 255) * 1.8, 1) * hold + Math.min((free[i] / 255) * 3, 1) * (1 - hold);
      mask.data[i + 1] = mask.data[i];
      mask.data[i] = Math.round(moves * 255);
      mask.data[i + 2] = Math.round(hold * 255);
    }
    return mask;
  }

  /** A PNG in white on black. */
  async file(): Promise<number[]> {
    const canvas = document.createElement("canvas");
    canvas.width = this.canvas.width;
    canvas.height = this.canvas.height;
    const context = canvas.getContext("2d")!;
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.drawImage(this.canvas, 0, 0);
    const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, "image/png"));
    return blob ? [...new Uint8Array(await blob.arrayBuffer())] : [];
  }
}

const VERTEX = `attribute vec2 a_Place;
varying vec2 v_TexCoord;
void main() {
  v_TexCoord = a_Place;
  gl_Position = vec4(a_Place.x * 2.0 - 1.0, 1.0 - a_Place.y * 2.0, 0.0, 1.0);
}`;

/** What Wallpaper Engine adds to its shaders. */
const FRAGMENT = `precision highp float;
#define texSample2D texture2D
#define saturate(x) clamp(x, 0.0, 1.0)
${fragment}`;

/** The picture as the effect of the wallpaper moves it, drawn with the same shader. */
export class MovingPicture {
  readonly canvas = document.createElement("canvas");
  private readonly gl: WebGLRenderingContext;
  private readonly program: WebGLProgram;
  private readonly places = new Map<string, WebGLUniformLocation | null>();
  private readonly picture: WebGLTexture;
  private readonly mask: WebGLTexture;
  private readonly face: WebGLTexture;
  private room = -1;
  private hasFace = false;
  private next = createMotion();
  /** How strong is told to the shader, see `setUp`. */
  private wanted: Wanted = {
    sway: { strength: 1, speed: 1 },
    legs: { strength: 1, speed: 1 },
    breathing: { strength: 1, speed: 1 },
    hair: { strength: 1, speed: 1, waves: 1 },
    blink: { strength: 1, speed: 1, pause: 1 },
    steady: false,
  };

  constructor(private readonly image: HTMLImageElement, private readonly pixels: ImageData) {
    const gl = this.canvas.getContext("webgl", { premultipliedAlpha: false, preserveDrawingBuffer: true });
    if (!gl) throw new Error("WebGL is not available");
    this.gl = gl;
    this.program = gl.createProgram();
    for (const [kind, text] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]] as const) {
      const shader = gl.createShader(kind)!;
      gl.shaderSource(shader, text);
      gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) ?? "shader");
      gl.attachShader(this.program, shader);
    }
    gl.linkProgram(this.program);
    gl.useProgram(this.program);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
    const place = gl.getAttribLocation(this.program, "a_Place");
    gl.enableVertexAttribArray(place);
    gl.vertexAttribPointer(place, 2, gl.FLOAT, false, 0, 0);
    gl.uniform1i(gl.getUniformLocation(this.program, "g_Texture1"), 1);
    gl.uniform1i(gl.getUniformLocation(this.program, "g_Texture2"), 2);
    this.picture = this.texture(0);
    this.mask = this.texture(1);
    this.face = this.texture(2);
  }

  private texture(unit: number): WebGLTexture {
    const { gl } = this;
    const texture = gl.createTexture();
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    return texture;
  }

  private set(name: string, ...values: number[]) {
    const { gl } = this;
    if (!this.places.has(name)) this.places.set(name, gl.getUniformLocation(this.program, `u_${name}`));
    const place = this.places.get(name) ?? null;
    if (values.length === 1) gl.uniform1fv(place, values);
    else if (values.length === 2) gl.uniform2fv(place, values);
    else if (values.length === 3) gl.uniform3fv(place, values);
    else gl.uniform4fv(place, values);
  }

  /** The same values as `constants` in motion.rs. */
  setUp(motion: Motion, painted: Painted) {
    const { gl } = this;
    const room = roomOf(motion);
    if (this.room !== room) {
      this.room = room;
      this.canvas.width = this.pixels.width + 2 * room;
      this.canvas.height = this.pixels.height + 2 * room;
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, this.picture);
      const { width, height } = this.canvas;
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(width * height * 4));
      gl.texSubImage2D(gl.TEXTURE_2D, 0, room, room, gl.RGBA, gl.UNSIGNED_BYTE, this.image);
      this.set("room", room);
      this.set("cut", ...cutEdges(motion, this.pixels));
    }
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.mask);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, painted.mask(motion, this.pixels));
    const { hair } = motion;
    this.set("size", this.pixels.width, this.pixels.height);
    this.set("legs", ...motion.feet, ...motion.waist);
    this.set("joints", ...jointsOf(motion).flat());
    this.set("chest", ...motion.chest, ...motion.neck);
    this.set("head", ...(motion.head ?? motion.neck));
    this.set("width", motion.width);
    this.set("across", ...chestAxis(motion));
    this.set("hair", ...(hair ? [...hair.top, Math.max(1, painted.length(hair.top))] : [0, 0, 1]));
    this.set("strength", motion.sway.strength, motion.breathing.strength, hair?.strength ?? 0, hair?.waves ?? 0);
    this.wanted.steady = motion.steady;
    this.set("lower", motion.legs.strength);
    this.wanted.legs.speed = motion.legs.speed;
    this.wanted.sway.speed = motion.sway.speed;
    this.wanted.breathing.speed = motion.breathing.speed;
    this.wanted.hair.speed = hair?.speed ?? 1;
    Object.assign(this.wanted.blink, { speed: motion.blink.speed, pause: motion.blink.pause });
    this.set("lash", motion.blink.lash);
    for (const i of [0, 1]) {
      const eye = motion.eyes[i];
      const { a, b } = eye ? axes(eye) : { a: [0, 0], b: [0, 0] };
      this.set(`corners${i + 1}`, ...a, ...b);
      this.set(`lids${i + 1}`, ...(eye ? [...eye.top, ...eye.bottom] : [0, 0, 0, 0]));
    }
  }

  /** The face without the eyes, for the same eyes as in `setUp`. */
  setFace({ area, lashes, face }: ClosedEyes) {
    const { gl } = this;
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, this.face);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, face);
    this.set("face", ...area);
    this.hasFace = true;
    lashes.forEach(({ color, ends }, i) => {
      this.set(`ink${i + 1}`, ...color);
      this.set(`ends${i + 1}`, ...ends);
    });
  }

  private show({ body, step, wind, blink }: MotionState) {
    this.set("body", ...body);
    this.set("step", ...step);
    this.set("wind", ...wind);
    this.set("blink", this.hasFace ? blink : 0);
    this.gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    this.gl.drawArrays(this.gl.TRIANGLE_STRIP, 0, 4);
  }
  /** The next moment. */
  play(seconds: number) {
    this.show(this.next(seconds, this.wanted));
  }
  /** Standing still, with the eyes closed. */
  closeEyes() {
    this.show({ body: [0, 0, 0, 0], step: [0, 0], wind: [0, 0, 0, 0], blink: 1 });
  }
  free() {
    this.gl.getExtension("WEBGL_lose_context")?.loseContext();
  }
}
