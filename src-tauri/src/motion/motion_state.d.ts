interface Part {
  /** 0 is off. */
  strength: number;
  speed: number;
}

export interface Wanted {
  sway: Part;
  breathing: Part;
  hair: Part & { waves: number };
  blink: Part & { pause: number };
}

/** The values of the effect that change over time. */
export interface MotionState {
  body: [number, number, number, number];
  wind: [number, number, number, number];
  blink: number;
}

export function createMotion(): (seconds: number, wanted: Wanted) => MotionState;
