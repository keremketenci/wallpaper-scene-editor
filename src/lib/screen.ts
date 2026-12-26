import type { Place, Shape } from "@/lib/backend";

export const SCREEN_W = 1920;
export const SCREEN_H = 1080;

/** Shows leftovers of the old background better than any color of the wallpaper. */
export const CHECK = [240, 225, 150] as const;
export const CHECK_COLOR = `rgb(${CHECK.join(" ")})`;

export function zoomed(place: Place, factor: number): Place {
  return { ...place, scale: Math.min(3, Math.max(0.05, place.scale * factor)) };
}

/** Moves the centre of visual mass (a column of the picture) to the middle of the screen. */
export function centered(place: Place, width: number, center: number): Place {
  return { ...place, x: SCREEN_W / 2 - (center - width / 2) * place.scale };
}

/**
 * As large as possible with everything of the character on the screen, so it touches two edges. Its centre
 * of visual mass is in the middle if there is room.
 */
export function fitted({ width, height, center, seen }: Shape & { width: number; height: number }): Place {
  const [left, top, right, bottom] = seen;
  const scale = Math.min(SCREEN_H / (bottom - top), SCREEN_W / (right - left));
  const { x } = centered({ x: 0, y: 0, scale }, width, center);
  const [low, high] = [(width / 2 - left) * scale, SCREEN_W - (right - width / 2) * scale];
  return { x: Math.min(high, Math.max(low, x)), y: SCREEN_H / 2 + ((top + bottom - height) / 2) * scale, scale };
}

/** Squares of the grid across the screen. Even, so that a line runs through the middle. */
export const GRID = { min: 4, max: 48, step: 2, normal: 16 };
