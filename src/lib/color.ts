import type { Color } from "@/lib/backend";

/** Hue 0 to 360, saturation and brightness 0 to 1. */
export type Hsv = [number, number, number];

export function cssColor([r, g, b]: Color): string {
  return `rgb(${r} ${g} ${b})`;
}

export function hexColor(color: Color): string {
  return "#" + color.map((n) => n.toString(16).padStart(2, "0")).join("");
}

/** Reads "#7a2038", "7a2038", "122, 32, 56", "122 32 56" and "rgb(122, 32, 56)"; null if it is none of them. */
export function parseColor(text: string): Color | null {
  const hex = /^#*([0-9a-f]{6})$/i.exec(text.trim())?.[1];
  if (hex) return [0, 2, 4].map((i) => parseInt(hex.slice(i, i + 2), 16)) as Color;
  const rgb = /^(?:rgba?\s*\()?\s*(\d{1,3})[\s,;]+(\d{1,3})[\s,;]+(\d{1,3})\s*(?:[,/]\s*[\d.]+%?\s*)?\)?;?$/i.exec(text.trim());
  const color = rgb?.slice(1).map(Number) as Color | undefined;
  return color?.every((n) => n <= 255) ? color : null;
}

export function toHsv(color: Color): Hsv {
  const [r, g, b] = color.map((n) => n / 255);
  const max = Math.max(r, g, b);
  const range = max - Math.min(r, g, b);
  if (!range) return [0, 0, max];
  const sector = max === r ? ((g - b) / range + 6) % 6 : max === g ? (b - r) / range + 2 : (r - g) / range + 4;
  return [sector * 60, range / max, max];
}

export function fromHsv([hue, saturation, brightness]: Hsv): Color {
  return [5, 3, 1].map((n) => {
    const k = (n + hue / 60) % 6;
    return Math.round(255 * brightness * (1 - saturation * Math.max(0, Math.min(k, 4 - k, 1))));
  }) as Color;
}
