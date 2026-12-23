import type { Place } from "@/lib/backend";

export const SCREEN_W = 1920;
export const SCREEN_H = 1080;

/** Shows leftovers of the old background better than any color of the wallpaper. */
export const CHECK_COLOR = "rgb(240 225 150)";

export function cssColor([r, g, b]: [number, number, number]): string {
  return `rgb(${r} ${g} ${b})`;
}

/** Where the clock and the media display are if they were never dragged: x, y, width, height. */
export const FURNITURE: { name: "clock" | "media"; box: [number, number, number, number] }[] = [
  { name: "clock", box: [95, 480, 535, 105] },
  { name: "media", box: [1535, 915, 320, 90] },
];

export function zoomed(place: Place, factor: number): Place {
  return { ...place, scale: Math.min(3, Math.max(0.05, place.scale * factor)) };
}

/** Moves the centre of visual mass (a column of the picture) to the middle of the screen. */
export function centered(place: Place, width: number, center: number): Place {
  return { ...place, x: SCREEN_W / 2 - (center - width / 2) * place.scale };
}

/** Squares of the grid across the screen. Even, so that a line runs through the middle. */
export const GRID = { min: 4, max: 48, step: 2, normal: 16 };
