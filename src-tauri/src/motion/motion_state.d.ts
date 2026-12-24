interface Part {
  /** 0 is off. */
  strength: number;
  speed: number;
}

export interface Wanted {
  sway: Part;
  /** Hips and knees. */
  legs: Part;
  breathing: Part;
  hair: Part & { waves: number };
  blink: Part & { pause: number };
  /** Rhythm of sway, legs and breathing: always the same instead of random. */
  steady: boolean;
}

/** The values of the effect that change over time. */
export interface MotionState {
  body: [number, number, number, number];
  step: [number, number];
  wind: [number, number, number, number];
  blink: number;
}

export function createMotion(): (seconds: number, wanted: Wanted) => MotionState;
