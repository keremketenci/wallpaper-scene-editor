import { useEffect, useState } from "react";
import { pictureUrl, type Color, type Display, type DisplayPlaces, type DisplayValue, type Movable, type Point } from "@/lib/backend";
import { cssColor } from "@/lib/color";
import { SCREEN_H, SCREEN_W } from "@/lib/screen";

// Draws the clock, the media display and so on like the scripts and shaders of the wallpaper do, see
// templates/character-stage. Numbers without a comment are from there.

/** x, y, width, height on the screen, y points down. */
export type Box = [number, number, number, number];
export type Part = "background" | "clock" | "media" | "heart" | "bars" | "trail" | "reaction";
export type Values = Record<string, DisplayValue>;

/** What is shown: the values by setting, and the places. */
export interface Arrangement {
  values: Values;
  places: DisplayPlaces;
}

/** The settings of the parts in the order of the page. The first one of most shows or hides it. */
export const PARTS: Record<Part, string[]> = {
  clock: [
    "datetime", "datetimestyle", "datetimesize", "datetimeopacity", "datetimecolor", "datetimelanguage",
    "datetime24h", "datetimeseconds", "datetimelayer", "lockdatetime",
  ],
  media: [
    "mediadisplay", "mediadisplaystyle", "mediadisplaysize", "mediadisplayopacity", "mediadisplaycolormode",
    "mediadisplaycolor", "mediadisplaydirection", "mediadisplaylayer", "lockmediadisplay",
  ],
  heart: ["audioresponsiveheart", "heartsize", "heartopacity", "heartcolor", "heartlayer", "heartbeat", "lockheart"],
  bars: ["audiobars", "audiobarside", "audiobaropacity", "audiobarcolor", "audiobarcount", "audiobarspacing", "audiobarlayer"],
  trail: ["mousetrail", "mousetrailcolor", "mousetrailsize", "mousetraillength"],
  reaction: ["mousereaction", "mousereactionstrength", "mousereactionspeed"],
  background: ["backgroundcolor"],
};
/** Is it of use with these values? */
export const applies = (name: string, values: Values) => name !== "mediadisplaycolor" || values.mediadisplaycolormode === "2";
export const SIZES: Record<Movable, string> = { clock: "datetimesize", media: "mediadisplaysize", heart: "heartsize" };
const LAYERS: Partial<Record<Part, string>> = {
  bars: "audiobarlayer",
  heart: "heartlayer",
  clock: "datetimelayer",
  media: "mediadisplaylayer",
};
/** From back to front. */
const ORDER = ["bars", "heart", "clock", "media"] as const;
export const isMovable = (part: Part): part is Movable => part in SIZES;

/** Pixels of a layer for one point of text. */
const POINT = 300 / 72;
interface Font {
  family: string;
  /** From the middle of a line down to where the letters stand, measured in Wallpaper Engine. */
  down: number;
}
const SEGOE: Font = { family: '"Segoe UI", sans-serif', down: 0.54 };
const SEGMENTS: Font = { family: '"Clock Segments", monospace', down: 0.4 };
const MONO: Font = { family: '"Clock Mono", monospace', down: 0.53 };
const FILES = { "Clock Segments": "Segment7Standard.otf", "Clock Mono": "RobotoMono-Regular.ttf" };

let fonts: Promise<unknown> | null = null;
/** The fonts of the digital clock come from Wallpaper Engine. Draw again when the value changes. */
export function useFonts(): boolean {
  const [ready, setReady] = useState(false);
  useEffect(() => {
    fonts ??= Promise.allSettled(
      Object.entries(FILES).map(async ([name, file]) => {
        document.fonts.add(await new FontFace(name, `url("${pictureUrl(`font/${file}`)}")`).load());
      }),
    );
    void fonts.then(() => setReady(true));
  }, []);
  return ready;
}

const number = (values: Values, name: string, otherwise = 1) => {
  const value = Number(values[name]);
  return Number.isFinite(value) ? value : otherwise;
};
const limit = (n: number, low: number, high: number) => Math.min(Math.max(n, low), high);

const measuring = document.createElement("canvas").getContext("2d")!;

/** One line of text in pixels of its layer, y points up. */
interface Line {
  text: string;
  font: Font;
  points: number;
  spacing?: number;
  x?: number;
  y: number;
  align?: CanvasTextAlign;
  alpha: number;
}

function setFont(context: CanvasRenderingContext2D, { font, points, spacing = 0 }: Line) {
  context.font = `${points * POINT}px ${font.family}`;
  context.letterSpacing = `${spacing}px`;
}
function widthOf(line: Line): number {
  setFont(measuring, line);
  return measuring.measureText(line.text).width;
}
function write(context: CanvasRenderingContext2D, line: Line) {
  const { text, font, points, x = 0, y, align = "center", alpha } = line;
  setFont(context, line);
  context.textAlign = align;
  context.textBaseline = "alphabetic";
  const before = context.globalAlpha;
  context.globalAlpha = before * alpha;
  context.fillText(text, x, -y + points * POINT * font.down);
  context.globalAlpha = before;
}

const two = (n: number) => String(n).padStart(2, "0");

/** What the clock says now. The third line of the digital one are the unlit segments. */
function clockLines(values: Values): Line[] {
  const now = new Date();
  const language = String(values.datetimelanguage ?? "en");
  const named = (part: "weekday" | "month") => {
    const name = now.toLocaleDateString(language, { [part]: "long" });
    return name[0].toLocaleUpperCase(language) + name.slice(1);
  };
  const [day, month, h] = [named("weekday"), named("month"), now.getHours()];
  const full = values.datetime24h === true;
  const time = [full ? two(h) : String(h % 12 || 12), two(now.getMinutes())];
  if (values.datetimeseconds) time.push(two(now.getSeconds()));
  const half = full ? "" : h < 12 ? " AM" : " PM";
  if (values.datetimestyle === "2") {
    return [
      { text: time.join(":") + half, font: SEGOE, points: 42, y: 40, alpha: 1 },
      { text: `${day}, ${now.getDate()} ${month}`, font: SEGOE, points: 10.5, spacing: 2, y: -92, alpha: 0.75 },
    ];
  }
  if (values.datetimestyle === "3") {
    const date = `${two(now.getDate())}.${two(now.getMonth() + 1)}.${now.getFullYear()}`;
    const gaps = time.join(" ");
    const digits = { font: SEGMENTS, points: 38, spacing: 6, y: 34 };
    return [
      { ...digits, text: gaps, alpha: 1 },
      { text: `${day.toLocaleUpperCase(language)}  ${date}${half}`, font: MONO, points: 10, spacing: 4, y: -82, alpha: 0.75 },
      { ...digits, text: gaps.replace(/\d/g, "8"), alpha: 0.07 },
    ];
  }
  const small = { font: SEGOE, points: 9.5, spacing: 12, alpha: 0.8 };
  return [
    { text: day.toLocaleUpperCase(language), font: SEGOE, points: 25, spacing: 34, y: 62, alpha: 1 },
    { ...small, text: `${now.getDate()} ${month.toLocaleUpperCase(language)} ${now.getFullYear()}`, y: -28 },
    { ...small, text: `–  ${time.join(":")}${half}  –`, y: -84 },
  ];
}

function drawClock(context: CanvasRenderingContext2D, { values }: Arrangement) {
  context.fillStyle = cssColor(values.datetimecolor as Color);
  const lines = clockLines(values);
  for (const line of lines) write(context, line);
  if (values.datetimestyle !== "3") return;
  // The font of the segments has no colon
  const { text } = lines[0];
  const wide = widthOf(lines[0]);
  for (let i = 0; i < text.length; i++) {
    if (text[i] !== " ") continue;
    const x = ((i - (text.length - 1) / 2) * wide) / text.length;
    write(context, { text: ":", font: SEGOE, points: 30, x, y: 38, alpha: 1 });
  }
}

/** Texts of the song on the card. */
export type Song = [title: string, artist: string];

interface Card {
  w: number;
  h: number;
  radius: number;
  /** Middle, half of its size and radius. */
  cover: [number, number, number, number];
  text: number;
  rows: [number, number];
  bar: [number, number, number];
  times: number | null;
}

function cardLines(song: Song): [Line, Line] {
  return [
    { text: song[0], font: SEGOE, points: 11.5, y: 0, alpha: 1 },
    { text: song[1], font: SEGOE, points: 9, y: 0, alpha: 0.72 },
  ];
}
/** Where everything goes, measured from the middle, with the cover on the right. */
function cardOf(values: Values, song: Song): Card {
  const wide = Math.max(...cardLines(song).map(widthOf));
  if (values.mediadisplaystyle === "3") {
    return { w: 468, h: 634, radius: 40, cover: [0, 83, 210, 26], text: 210, rows: [-172, -222], bar: [-210, 210, -262], times: -288 };
  }
  if (values.mediadisplaystyle === "2") {
    const w = limit(wide, 260, 1300);
    return { w: w + 40, h: 160, radius: 30, cover: [w / 2, 0, 0, 0], text: w / 2, rows: [34, -18], bar: [-w / 2, w / 2, -62], times: null };
  }
  const w = limit(wide, 260, 1240);
  const all = 12 + 156 + 28 + w + 36;
  const right = all / 2;
  return {
    w: all, h: 180, radius: 32, cover: [right - 90, 0, 78, 22], text: right - 196,
    rows: [36, -16], bar: [right - 196 - w, right - 196, -58], times: null,
  };
}

const DARK: Color = [23, 26, 31];
const WHITE: Color = [255, 255, 255];
const mix = (a: Color, b: Color, part: number) => a.map((n, i) => Math.round(n + (b[i] - n) * part)) as Color;

/** The card and what is on it. The colors of the song are different for every one, so the preview has none. */
function cardColors(values: Values): { back: Color; text: Color } {
  const color = values.mediadisplaycolor as Color | undefined;
  if (values.mediadisplaycolormode !== "2" || !color) return { back: DARK, text: WHITE };
  if (values.mediadisplaystyle === "2") return { back: DARK, text: color };
  const light = (color[0] * 0.3 + color[1] * 0.59 + color[2] * 0.11) / 255;
  return { back: color, text: light > 0.6 ? DARK : WHITE };
}

function drawCard(context: CanvasRenderingContext2D, { values, places }: Arrangement, song: Song) {
  const card = cardOf(values, song);
  const { back, text } = cardColors(values);
  const cover = mix(back, WHITE, 0.08);
  const direction = String(values.mediadisplaydirection ?? "0");
  const left = direction === "0" ? (places.media?.[0] ?? 0) <= 50 : direction === "2";
  const mirror = left ? -1 : 1;
  const round = (x: number, y: number, w: number, h: number, r: number, style: string) => {
    context.beginPath();
    context.roundRect(x - w / 2, -y - h / 2, w, h, r);
    context.fillStyle = style;
    context.fill();
  };
  if (values.mediadisplaystyle !== "2") {
    round(0, 0, card.w, card.h, card.radius, `rgb(${back.join(" ")} / 0.72)`);
    context.strokeStyle = "rgb(255 255 255 / 0.1)";
    context.lineWidth = 2;
    context.stroke();
    const [x, y, half, r] = card.cover;
    const middle = x * mirror;
    round(middle, y, 2 * half, 2 * half, r, cssColor(cover));
    // A note
    context.save();
    context.translate(middle, -y);
    context.scale(half, half);
    context.fillStyle = cssColor(mix(cover, text, 0.6));
    context.beginPath();
    context.ellipse(-0.2, 0.26, 0.13, 0.13, 0, 0, 2 * Math.PI);
    context.ellipse(0.24, 0.18, 0.13, 0.13, 0, 0, 2 * Math.PI);
    context.fill();
    context.fillRect(-0.13, -0.38, 0.06, 0.64);
    context.fillRect(0.31, -0.46, 0.06, 0.64);
    context.beginPath();
    context.moveTo(-0.13, -0.38);
    context.lineTo(0.37, -0.47);
    context.lineTo(0.37, -0.35);
    context.lineTo(-0.13, -0.26);
    context.fill();
    context.restore();
  }
  const align = left ? "left" : "right";
  cardLines(song).forEach((line, i) => {
    context.fillStyle = cssColor(text);
    write(context, { ...line, x: card.text * mirror, y: card.rows[i], align });
  });
  const [a, b] = [card.bar[0] * mirror, card.bar[1] * mirror].sort((m, n) => m - n);
  const head = a + (b - a) * 0.35;
  round((a + b) / 2, card.bar[2], b - a, 6, 3, `rgb(${text.join(" ")} / 0.24)`);
  round((a + head) / 2, card.bar[2], head - a, 6, 3, cssColor(text));
  round(head, card.bar[2], 13, 13, 6.5, cssColor(text));
  if (card.times !== null) {
    context.fillStyle = cssColor(text);
    const line = { font: SEGOE, points: 6.5, y: card.times, alpha: 0.6 };
    write(context, { ...line, text: "1:10", x: -210, align: "left" });
    write(context, { ...line, text: "3:20", x: 210, align: "right" });
  }
}

/** Pixels of the picture of the heart, which is 300 pixels of the screen at size 1. */
const HEART = 600;
let heart: { color: string; picture: HTMLCanvasElement } | null = null;

/** The shader heart.frag without the beat. */
function heartPicture(color: Color): HTMLCanvasElement {
  const name = cssColor(color);
  if (heart?.color === name) return heart.picture;
  const picture = document.createElement("canvas");
  picture.width = picture.height = HEART;
  const context = picture.getContext("2d")!;
  const image = context.createImageData(HEART, HEART);
  const rgb = color.map((n) => n / 255);
  const part = (n: number) => limit(n, 0, 1);
  const [circle, radius, tip, touch, notch] = [0.52, 0.575, -1.3, [0.91908, -0.41396], 0.24541];
  const side = [-touch[0], tip - touch[1]];
  for (let j = 0; j < HEART; j++) {
    for (let i = 0; i < HEART; i++) {
      const px = ((i + 0.5) / HEART - 0.5) * 4.2;
      const y = (0.5 - (j + 0.5) / HEART) * 4.2 - 0.36;
      const x = Math.abs(px);
      const [cx, tx, ty] = [x - circle, x - touch[0], y - touch[1]];
      const along = tx * side[0] + ty * side[1];
      const at = part(along / (side[0] ** 2 + side[1] ** 2));
      const toSide = Math.hypot(tx - side[0] * at, ty - side[1] * at);
      const angle = Math.atan2(y, cx);
      const round = Math.hypot(cx, y);
      const toCircle =
        angle > -0.8037 && angle < 2.70065 ? Math.abs(round - radius) : Math.min(Math.hypot(x, y - notch), Math.hypot(tx, ty));
      const inTip = y < 0 && along > 0 && side[0] * ty - side[1] * tx < 0;
      const d = Math.min(toSide, toCircle) * (round < radius || inTip ? -1 : 1);
      const inside = part(0.5 - d / 0.009);
      const shade = 0.45 + 0.67 * part(y * 0.42 + 0.55) + Math.exp(-part(-d) * 13) * 0.55;
      const light = Math.exp(-6.5 * ((px + 0.5) ** 2 + ((y - 0.2) * 1.7) ** 2)) * 0.42;
      const fade = part((d - 0.35) / 0.65);
      const glow = Math.exp(-Math.max(d, 0) * 6.5) * 0.3 * (1 - fade * fade * (3 - 2 * fade));
      const k = (j * HEART + i) * 4;
      rgb.forEach((c, n) => {
        const outer = c * 0.88 + 0.12;
        image.data[k + n] = 255 * (outer + (part(c * shade + light) - outer) * inside);
      });
      image.data[k + 3] = 255 * Math.max(inside, glow);
    }
  }
  context.putImageData(image, 0, 0);
  heart = { color: name, picture };
  return picture;
}

/** The audio bars as they could be in the middle of a song, see audio_bars.frag. */
function drawBars(context: CanvasRenderingContext2D, { values }: Arrangement) {
  const side = String(values.audiobarside ?? "0");
  const upright = side === "0" || side === "1";
  const length = upright ? SCREEN_H : SCREEN_W;
  const count = Math.max(2, Math.floor(number(values, "audiobarcount", 95)));
  const height = length / count;
  const thick = Math.max(1, height * (1 - limit(number(values, "audiobarspacing", 0.3), 0, 1) * 0.92)) / 2;
  const color = values.audiobarcolor as Color;
  context.save();
  // x points from the edge of the screen, y along it
  if (side === "0") context.transform(-1, 0, 0, 1, SCREEN_W, 0);
  if (side === "2") context.transform(0, 1, 1, 0, 0, 0);
  if (side === "3") context.transform(0, -1, 1, 0, 0, SCREEN_H);
  const shades = context.createLinearGradient(0, 0, 440, 0);
  const lit = (k: number) => cssColor(color.map((n) => Math.min(255, Math.round(n * k))) as Color);
  shades.addColorStop(0, lit(0.8));
  shades.addColorStop(1, lit(1.3));
  context.fillStyle = shades;
  context.beginPath();
  for (let bar = 0; bar < count; bar++) {
    const away = Math.abs(((bar + 0.5) / count) * 2 - 1);
    const tone = away ** 1.35 * 62;
    const loud = 0.55 * Math.exp(-tone / 14) * (0.62 + 0.38 * Math.sin(tone * 0.9) * Math.sin(tone * 0.37 + 1));
    const far = 3 + loud * (440 - thick - 6);
    context.roundRect(-thick, (bar + 0.5) * height - thick, far + 2 * thick, 2 * thick, thick);
  }
  context.fill();
  context.restore();
}

/** As if the mouse had just come from the left. */
function drawTrail(context: CanvasRenderingContext2D, { values }: Arrangement) {
  const radius = 30 * number(values, "mousetrailsize", 0.3);
  const long = 700 * number(values, "mousetraillength");
  const steps = 80;
  context.save();
  context.fillStyle = cssColor(values.mousetrailcolor as Color);
  context.shadowColor = context.fillStyle;
  context.shadowBlur = radius;
  context.beginPath();
  for (const way of [1, -1]) {
    for (let n = 0; n <= steps; n++) {
      const part = way === 1 ? n / steps : 1 - n / steps;
      const x = SCREEN_W / 2 + 350 - long * (1 - part);
      const y = 840 + 70 * Math.sin((x - 500) / 170);
      context.lineTo(x, y + way * part * radius * 0.6);
    }
  }
  context.fill();
  context.restore();
}

/** Whether the wallpaper has this part and it is switched on. */
export function isOn({ values }: Arrangement, part: Part): boolean {
  return part === "background" || values[PARTS[part][0]] === true;
}

/** The clock has the same middle on every day, so its place is for the width of a short date. See clock_place.js. */
function leastOf(part: Movable, values: Values): number | undefined {
  if (part !== "clock") return undefined;
  return ({ "2": 100, "3": 120 }[String(values.datetimestyle)] ?? 130) * number(values, SIZES.clock);
}
const onScreen = (middle: number, half: number, end: number) => (half * 2 >= end ? end / 2 : limit(middle, half, end - half));
/** The middle of something `half` * 2 large for its place from 0 to 100, see part_place.js. */
function middleAt(place: number, half: number, end: number, least = half): number {
  const from = Math.min(least, half);
  return onScreen(from + ((end - 2 * from) * place) / 100, half, end);
}
/** The other way round, in the steps of the setting. */
function placeAt(middle: number, half: number, end: number, least = half): number {
  if (half * 2 >= end) return 50;
  if (middle <= half) return 0;
  if (middle >= end - half) return 100;
  const from = Math.min(least, half);
  return Number((Math.round(((middle - from) / (end - 2 * from)) * 2000) / 20).toFixed(2));
}

function extentOf(part: Movable, values: Values, size: number, song: Song): Point {
  if (part === "heart") return [156 * size, 134 * size];
  if (part === "clock") return [Math.max(200, ...clockLines(values).map(widthOf)) * 0.5 * size, 130 * size];
  const card = cardOf(values, song);
  return [card.w * 0.5 * size, card.h * 0.5 * size];
}

/** Where a part is, `null` if it is not there or off. */
export function boxOf(shown: Arrangement, part: Movable, song: Song): Box | null {
  const at = shown.places[part];
  if (!at || !isOn(shown, part)) return null;
  const size = number(shown.values, SIZES[part]);
  const [w, h] = extentOf(part, shown.values, size, song);
  const x = middleAt(at[0], w / 2, SCREEN_W, leastOf(part, shown.values));
  const y = SCREEN_H - middleAt(at[1], h / 2, SCREEN_H);
  return [x - w / 2, y - h / 2, w, h];
}

/** The place that is saved for the middle of a part. */
export function placeFor(part: Movable, [x, y]: Point, [, , w, h]: Box, values: Values): Point {
  return [placeAt(x, w / 2, SCREEN_W, leastOf(part, values)), placeAt(SCREEN_H - y, h / 2, SCREEN_H)];
}

/** Draws the parts in front of the character or those behind it, in pixels of the screen. */
export function drawParts(context: CanvasRenderingContext2D, shown: Arrangement, behind: boolean, song: Song) {
  const { values } = shown;
  for (const part of ORDER) {
    if (!isOn(shown, part) || (String(values[LAYERS[part]!]) === "2") !== behind) continue;
    context.save();
    context.globalAlpha *= number(values, PARTS[part].find((name) => name.endsWith("opacity"))!);
    if (part === "bars") {
      drawBars(context, shown);
    } else {
      const box = boxOf(shown, part, song);
      if (box) {
        const size = number(values, SIZES[part]);
        context.translate(box[0] + box[2] / 2, box[1] + box[3] / 2);
        if (part === "heart") {
          context.scale(size, size);
          context.drawImage(heartPicture(values.heartcolor as Color), -150, -150, 300, 300);
        } else {
          context.scale(size / 2, size / 2);
          if (part === "clock") drawClock(context, shown);
          else drawCard(context, shown, song);
        }
      }
    }
    context.restore();
  }
}

/** The trail is only there while the mouse moves, so it is shown while its settings are open. */
export function drawTrailOf(context: CanvasRenderingContext2D, shown: Arrangement) {
  if (isOn(shown, "trail")) drawTrail(context, shown);
}

/** Pixels the character moves with the mouse at the edge of the screen, see characters_position.js. */
const REACH: Point = [40, 20];

/** Goes on with the reaction of the character to the mouse, both from the top left of the screen. */
export function react(old: Point, mouse: Point, { values }: Arrangement, seconds: number): Point {
  const strength = values.mousereaction === true ? number(values, "mousereactionstrength") : 0;
  const part = 1 - Math.exp(-3.5 * number(values, "mousereactionspeed") * Math.min(seconds, 0.1));
  const next = (n: number, i: number, end: number) =>
    n + (-limit((mouse[i] / end) * 2 - 1, -1, 1) * REACH[i] * strength - n) * part;
  return [next(old[0], 0, SCREEN_W), next(old[1], 1, SCREEN_H)];
}

/** The end of a picture that reaches the edge of the screen is cut off there: it must not be seen. */
export function hiddenEnds([x, y]: Point, [left, top, w, h]: Box): Point {
  const within = (way: number, low: number, high: number, end: number) =>
    limit(way, high >= end - 0.5 ? Math.min(0, end - high) : -Infinity, low <= 0.5 ? Math.max(0, -low) : Infinity);
  return [within(x, left, left + w, SCREEN_W), within(y, top, top + h, SCREEN_H)];
}

/** The movable part at a point of the screen, the front one first. */
export function partAt(shown: Arrangement, [x, y]: Point, song: Song): Movable | null {
  const front = [...ORDER].reverse().filter((part) => isMovable(part));
  front.sort((a, b) => Number(shown.values[LAYERS[a]!]) - Number(shown.values[LAYERS[b]!]));
  const hit = front.find((part) => {
    const box = boxOf(shown, part as Movable, song);
    return box && x >= box[0] && x <= box[0] + box[2] && y >= box[1] && y <= box[1] + box[3];
  });
  return (hit as Movable | undefined) ?? null;
}

/** What is saved in the wallpaper. */
export function arrangementOf(display: Display): Arrangement {
  const values = Object.fromEntries(Object.entries(display.settings).map(([name, { value }]) => [name, value]));
  return { values, places: display.places };
}
