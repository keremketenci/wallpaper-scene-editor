import type { Eye, Motion, Point } from "@/lib/backend";
import fragment from "../../src-tauri/src/motion/character_motion.frag?raw";
import { createMotion, type MotionState, type Wanted } from "../../src-tauri/src/motion/motion_state.js";

/** The painted hair has half the size of the picture, see PART in motion.rs. */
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

type Skin = [number, number, number];

/** The color of the skin above and below an eye, the same as `skin_of` in motion.rs. */
function skin(eye: Eye, { width: w, height: h, data }: ImageData): [Skin, Skin] {
  const { a, width, right, down } = axes(eye);
  const whole = Math.max(1, dot(minus(eye.bottom, eye.top), down));
  const row = (from: Point, away: number): Skin => {
    const depth = dot(minus(from, a), down) + away;
    const found: Skin[] = [];
    for (let i = 0; i <= 16; i++) {
      const along = width * (0.3 + (0.4 * i) / 16);
      const [x, y] = [0, 1].map((k) => Math.round(a[k] + right[k] * along + down[k] * depth));
      const at = (y * w + x) * 4;
      if (x < 0 || y < 0 || x >= w || y >= h || data[at + 3] <= 200) continue;
      found.push([data[at] / 255, data[at + 1] / 255, data[at + 2] / 255]);
    }
    if (!found.length) return [0.85, 0.7, 0.63];
    const light = (c: Skin) => c[0] + c[1] + c[2];
    found.sort((p, q) => light(p) - light(q));
    const third = Math.floor(found.length / 3);
    const middle = found.slice(third, found.length - third);
    return [0, 1, 2].map((k) => middle.reduce((sum, c) => sum + c[k], 0) / middle.length) as Skin;
  };
  return [row(eye.top, -whole * 0.35), row(eye.bottom, whole * 0.5)];
}

export interface Line {
  erase: boolean;
  /** Only paints what has a color like the spot where the line starts, and nothing on these eyes. */
  similar: boolean;
  eyes: Eye[];
  /** In pixels of the picture. */
  radius: number;
  points: Point[];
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
  /** The picture in the same size, also blurred, so that thin lines between strands count as hair. */
  private readonly colors: ImageData[];

  constructor(picture: ImageData, image: HTMLImageElement, saved: HTMLImageElement | null) {
    const { width, height } = picture;
    this.colors = ["none", `blur(${Math.max(1, height / 700)}px)`].map((filter) => {
      const canvas = document.createElement("canvas");
      canvas.width = Math.ceil(width / PART);
      canvas.height = Math.ceil(height / PART);
      const context = canvas.getContext("2d", { willReadFrequently: true })!;
      context.filter = filter;
      context.drawImage(image, 0, 0, width / PART, height / PART);
      return context.getImageData(0, 0, canvas.width, canvas.height);
    });
    for (const canvas of [this.canvas, this.tinted, this.start, this.single]) {
      canvas.width = Math.ceil(width / PART);
      canvas.height = Math.ceil(height / PART);
    }
    this.context = this.canvas.getContext("2d", { willReadFrequently: true })!;
    if (saved) this.load(saved);
    this.redraw([]);
  }

  /** Starts from the hair in this picture. */
  load(saved: HTMLImageElement) {
    const context = this.start.getContext("2d", { willReadFrequently: true })!;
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
    this.tint();
  }

  private stroke(line: Line, points: Point[]) {
    const { context } = this;
    context.globalCompositeOperation = line.erase ? "destination-out" : "source-over";
    if (!line.similar || line.erase) return this.path(context, line, points);
    const single = this.single.getContext("2d", { willReadFrequently: true })!;
    const reach = line.radius / PART + 2;
    const [xs, ys] = [0, 1].map((i) => points.map((p) => p[i] / PART));
    const x = Math.max(0, Math.floor(Math.min(...xs) - reach));
    const y = Math.max(0, Math.floor(Math.min(...ys) - reach));
    const w = Math.min(this.single.width, Math.ceil(Math.max(...xs) + reach)) - x;
    const h = Math.min(this.single.height, Math.ceil(Math.max(...ys) + reach)) - y;
    if (w <= 0 || h <= 0) return;
    single.clearRect(x, y, w, h);
    this.path(single, line, points);
    // Red eyes under red hair: the color alone does not tell them apart, and painted eyes do not close
    single.globalCompositeOperation = "destination-out";
    for (const eye of line.eyes) this.around(single, eye);
    single.globalCompositeOperation = "source-over";
    const drawn = single.getImageData(x, y, w, h);
    const alike = this.alike(line.points[0]);
    for (let j = 0; j < h; j++) {
      for (let i = 0; i < w; i++) {
        const at = (j * w + i) * 4 + 3;
        if (drawn.data[at]) drawn.data[at] *= alike(((y + j) * this.single.width + x + i) * 4);
      }
    }
    single.putImageData(drawn, x, y);
    context.drawImage(this.single, x, y, w, h, x, y, w, h);
  }

  /** How much the color of a pixel is like the one around this point, from 0 to 1. */
  private alike([px, py]: Point): (at: number) => number {
    const [, soft] = this.colors;
    const { width, height } = this.single;
    const x = Math.min(width - 1, Math.max(0, Math.round(px / PART)));
    const y = Math.min(height - 1, Math.max(0, Math.round(py / PART)));
    const wanted = soft.data.slice((y * width + x) * 4, (y * width + x) * 4 + 3);
    const light = (c: Uint8ClampedArray, i: number) => (c[i] + c[i + 1] + c[i + 2]) / 3 + 1;
    const own = light(wanted, 0);
    return (at) => {
      let best = 0;
      for (const { data } of this.colors) {
        if (data[at + 3] < 40) continue;
        // Shadows and shine on hair keep its tint. The darker, the less a tint can be told
        const l = light(data, at);
        const tint = Math.hypot(...[0, 1, 2].map((k) => data[at + k] / l - wanted[k] / own));
        const away = tint * Math.min(1, l / 70) * 2.6 + Math.abs(Math.log(l / own)) * 0.45;
        best = Math.max(best, Math.min(1, Math.max(0, (1.05 - away) * 3)));
      }
      return best;
    };
  }

  /** Fills an eye with its lashes. */
  private around(context: CanvasRenderingContext2D, { corners, top, bottom }: Eye) {
    const points = [corners[0], top, corners[1], bottom];
    context.lineWidth = (Math.hypot(...minus(corners[1], corners[0])) * 0.3) / PART;
    context.lineJoin = "round";
    context.beginPath();
    for (const [x, y] of points) context.lineTo(x / PART, y / PART);
    context.closePath();
    context.fill();
    context.stroke();
  }

  private path(context: CanvasRenderingContext2D, line: Line, points: Point[]) {
    context.strokeStyle = "#fff";
    context.lineWidth = Math.max(1, (2 * line.radius) / PART);
    context.lineCap = context.lineJoin = "round";
    context.beginPath();
    context.moveTo(points[0][0] / PART, points[0][1] / PART);
    for (const [x, y] of points) context.lineTo(x / PART, y / PART);
    context.stroke();
  }

  private tint() {
    const context = this.tinted.getContext("2d")!;
    context.globalCompositeOperation = "source-over";
    context.clearRect(0, 0, this.tinted.width, this.tinted.height);
    context.drawImage(this.canvas, 0, 0);
    context.globalCompositeOperation = "source-in";
    context.fillStyle = "#22d3ee";
    context.fillRect(0, 0, this.tinted.width, this.tinted.height);
  }

  /** From `top` to the tips, without the very last hair. 0 if nothing is painted. */
  length(top: Point): number {
    const { width, height } = this.canvas;
    const { data } = this.context.getImageData(0, 0, width, height);
    const far: number[] = [];
    for (let y = 0; y < height; y += 3) {
      for (let x = 0; x < width; x += 3) {
        if (data[(y * width + x) * 4 + 3] > 128) far.push(Math.hypot(x * PART - top[0], y * PART - top[1]));
      }
    }
    far.sort((a, b) => a - b);
    return far.length ? Math.round(far[Math.floor(far.length * 0.98)]) : 0;
  }

  /** What the effect reads, the same as `mask` in motion.rs. */
  mask(motion: Motion, picture: ImageData): ImageData {
    const { width, height } = this.canvas;
    const surface = () => {
      const canvas = document.createElement("canvas");
      canvas.width = width;
      canvas.height = height;
      const context = canvas.getContext("2d", { willReadFrequently: true })!;
      context.fillRect(0, 0, width, height);
      return context;
    };
    const hair = surface();
    hair.drawImage(this.canvas, 0, 0);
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
  private room = -1;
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
    this.picture = this.texture(0);
    this.mask = this.texture(1);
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
    this.set("chest", ...motion.chest, ...motion.neck);
    this.set("width", motion.width);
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
      const [above, below] = eye ? skin(eye, this.pixels) : [[0, 0, 0], [0, 0, 0]];
      this.set(`corners${i + 1}`, ...a, ...b);
      this.set(`lids${i + 1}`, ...(eye ? [...eye.top, ...eye.bottom] : [0, 0, 0, 0]));
      this.set(`above${i + 1}`, ...above);
      this.set(`below${i + 1}`, ...below);
    }
  }

  private show({ body, step, wind, blink }: MotionState) {
    this.set("body", ...body);
    this.set("step", ...step);
    this.set("wind", ...wind);
    this.set("blink", blink);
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
