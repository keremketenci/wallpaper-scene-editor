// How a character moves over time: body, breath, wind in the hair and blinking. Used by the wallpaper
// (inside of characters_motion.js) and by the preview in Wallpaper Scene Editor. Where all of it is on
// the picture: character_motion.frag.
const TURN = 2 * Math.PI;
const smooth = (x) => { const t = Math.min(Math.max(x, 0), 1); return t * t * (3 - 2 * t); };
const smoothstep = (a, b, x) => smooth((x - a) / (b - a));
const between = (a, b) => a + Math.random() * (b - a);
const mix = (a, b, part) => a + (b - a) * part;

/** One breath from 0 to 1: in, a short stop, slowly out, a rest. */
function breathAt(part) {
	if (part < 0.36) return smooth(part / 0.36);
	if (part < 0.42) return 1;
	return part < 0.9 ? 1 - smooth((part - 0.42) / 0.48) : 0;
}

/** How far the eyes are closed. "time" is counted from the start of the blink. */
function lidAt(time, [down, hold, up]) {
	if (time < down) return smooth(time / down);
	if (time < down + hold) return 1;
	return time < down + hold + up ? 1 - smooth((time - down - hold) / up) : 0;
}

/**
 * Returns a function that is called for every frame with the seconds since the last one and the
 * "strength" (0: off) and "speed" of "sway", "legs", "breathing", "hair" and "blink", and tells the values of
 * the effect. 1 is normal. "waves" is how much of the hair's movement are ripples, "pause" how long
 * the eyes stay open. "steady" is the rhythm of the body: always the same instead of a random one.
 */
export function createMotion() {
	const strength = { sway: 0, legs: 0, breathing: 0, hair: 0, blink: 0 };
	let time = Math.random() * 100; // of the sway
	let legs = time; // the same, so they fit together as long as both are equally fast
	let steady = null; // 0 to 1, so that the rhythm does not jump when it is changed
	const breath = { part: 0, seconds: 4.2, depth: 0.9, untilDeep: 3 };
	const lids = { wait: between(1.5, 4), time: 0, parts: [0.07, 0.03, 0.15], again: false };
	const hair = { time: Math.random() * 100, x: 0, speed: 0, before: 0, slow: Math.random() * TURN, fast: Math.random() * TURN };

	return function next(seconds, wanted) {
		const dt = Math.min(Math.max(seconds, 0), 0.1);
		for (const part in strength) strength[part] += (wanted[part].strength - strength[part]) * (1 - Math.exp(-3 * dt));
		const rhythm = wanted.steady ? 1 : 0;
		steady = steady === null ? rhythm : steady + (rhythm - steady) * (1 - Math.exp(-2 * dt));
		time += dt * wanted.sway.speed;
		legs += dt * wanted.legs.speed;
		// Waves whose lengths do not fit together, so that it never visibly repeats
		const wave = (length, start, now = time) => Math.sin(now * TURN / length + start);

		// The steady rhythm is a single wave that never rests
		const both = (random, start, now) => mix(random, 0.95 * wave(6, start, now), steady);

		const lean = strength.sway * both(0.62 * wave(7.7, 0) + 0.38 * wave(12.9, 1.3), 0);
		const shift = both(0.7 * wave(7.7, -1.1, legs) + 0.3 * wave(17.3, 0.4, legs), -1.1, legs);
		const hip = strength.legs * shift;
		const head = strength.sway * both(0.55 * wave(9.7, 2.1) + 0.3 * wave(5.9, 0.6) - 0.25 * wave(7.7, -0.5), 1.2);
		// The knees follow the hips. With the weight on one leg the body is a little lower
		const knee = strength.legs * both(0.7 * wave(7.7, -2, legs) + 0.3 * wave(13.7, 1.9, legs), -2, legs);
		const dip = strength.legs * shift * shift;

		breath.part += dt * wanted.breathing.speed / breath.seconds;
		if (breath.part >= 1) {
			breath.part = 0;
			// A deep breath now and then
			const deep = --breath.untilDeep <= 0;
			if (deep) breath.untilDeep = Math.round(between(4, 7));
			breath.depth = deep ? between(1.35, 1.5) : between(0.8, 1);
			breath.seconds = mix(deep ? between(5.2, 6) : between(3.8, 4.7), 4.2, steady);
		}
		const even = 0.5 - 0.5 * Math.cos(breath.part * TURN);
		const air = strength.breathing * mix(breath.depth * breathAt(breath.part), even, steady);

		// Gusts come and go. The hair follows like a pendulum and lags behind the head
		const fast = dt * wanted.hair.speed;
		hair.time += fast;
		const gust = smoothstep(-0.2, 1.1,
			0.5 * wave(11.3, 0.9, hair.time) + 0.35 * wave(6.1, 2.2, hair.time) + 0.3 * wave(23, 0, hair.time));
		const place = 0.8 * lean + 0.6 * head;
		const moved = dt > 0 ? (place - hair.before) / dt : 0;
		hair.before = place;
		const wind = strength.hair * (0.95 * gust - 0.2 + 0.15 * wave(3.7, 0, hair.time));
		hair.speed += (7 * (wind - hair.x) - 2.6 * hair.speed - 1.6 * moved * strength.hair) * fast;
		hair.x += hair.speed * fast;
		// Ripples run faster with more wind
		hair.slow = (hair.slow + fast * (1.5 + 1.3 * gust)) % (TURN * 5);
		hair.fast = (hair.fast + fast * (2.5 + 2.4 * gust)) % TURN;

		let closed = 0;
		if (lids.wait > 0) {
			lids.wait -= dt / wanted.blink.pause;
			lids.time = 0;
		} else {
			lids.time += dt * wanted.blink.speed;
			closed = lidAt(lids.time, lids.parts);
			if (lids.time > lids.parts[0] + lids.parts[1] + lids.parts[2]) {
				// Sometimes twice in a row, sometimes slowly
				lids.again = !lids.again && Math.random() < 0.16;
				lids.wait = lids.again ? 0.09 : between(2.6, 6.8);
				lids.parts = Math.random() < 0.15 ? [0.13, 0.09, 0.26] : [0.07, 0.035, 0.15];
			}
		}
		return {
			body: [lean, hip, head, air],
			step: [knee, dip],
			wind: [hair.x, strength.hair * wanted.hair.waves * (0.4 + 0.6 * gust), hair.slow, hair.fast],
			blink: closed * Math.min(strength.blink, 1),
		};
	};
}

/**
 * How far the body moves a point of the picture, the same as in character_motion.frag. For what is
 * a layer of its own, like a cigarette. Not for spots at the edge of the picture. "points" are feet, waist, chest, neck and half of the chest
 * ("width"), and how strong this character sways, moves its legs and breathes.
 */
export function bodyOffset([x, y], points, body, step) {
	const { feet, waist, chest, neck, width, sway, legs, breathing } = points;
	const [lean, head] = [body[0] * sway, body[2] * sway];
	const air = body[3] * breathing;
	const [hip, knee, dip] = [body[1], ...step].map((n) => n * legs);
	const dot = (ax, ay, bx, by) => ax * bx + ay * by;
	const bell = (n) => Math.exp(-n * n);
	const torso = Math.max(Math.hypot(neck[0] - waist[0], neck[1] - waist[1]), 1);
	const tall = Math.max(Math.hypot(neck[0] - feet[0], neck[1] - feet[1]), 1);
	const up = [(neck[0] - feet[0]) / tall, (neck[1] - feet[1]) / tall];
	const height = Math.min(Math.max(dot(x - feet[0], y - feet[1], ...up) / tall, 0), 1.5);
	const belt = Math.max(dot(waist[0] - feet[0], waist[1] - feet[1], ...up) / tall, 0.1);
	const ground = smoothstep(0, 0.3, height);
	const hips = bell((height - belt * 0.88) / 0.24) * ground;
	const knees = bell((height - belt * 0.5) / 0.2) * ground;
	const aside = torso * (lean * 0.05 * Math.pow(height, 1.5) + hip * 0.045 * hips + knee * 0.035 * knees);
	const down = torso * dip * 0.016 * smoothstep(0, belt * 0.8, height);

	const spine = [(neck[0] - waist[0]) / torso, (neck[1] - waist[1]) / torso];
	const along = dot(x - waist[0], y - waist[1], ...spine) / torso;
	const turn = head * 0.033 * smoothstep(0.98, 1.5, along);
	const lift = torso * air * 0.029 * smoothstep(0.05, 0.8, along) * (1 - 0.4 * smoothstep(0.95, 1.5, along));
	const out = dot(x - chest[0], y - chest[1], -spine[1], spine[0]);
	const far = Math.abs(out) / Math.max(width, 1);
	const ribs = bell((along - dot(chest[0] - waist[0], chest[1] - waist[1], ...spine) / torso) / 0.32);
	const wide = width * Math.min(far, 1) * (1 - smoothstep(1, 2.2, far)) * Math.sign(out) * ribs * air * 0.024;
	const offset = [
		-up[1] * aside - up[0] * down - (y - neck[1]) * turn + spine[0] * lift - spine[1] * wide,
		up[0] * aside - up[1] * down + (x - neck[0]) * turn + spine[1] * lift + spine[0] * wide,
	];
	const less = Math.pow(1 + Math.pow(Math.hypot(...offset) / (torso * 0.2), 4), -0.25); // atMost
	return offset.map((n) => n * less);
}
