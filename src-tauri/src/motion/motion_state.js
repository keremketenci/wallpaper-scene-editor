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
		// In small steps, a pendulum gets out of control in large ones
		const steps = Math.ceil(fast / 0.03);
		for (let i = 0; i < steps; i++) {
			hair.speed += (7 * (wind - hair.x) - 2.6 * hair.speed - 1.6 * moved * strength.hair) * fast / steps;
			hair.x += hair.speed * fast / steps;
		}
		// Ripples run faster with more wind
		hair.slow = (hair.slow + fast * (1.5 + 1.3 * gust)) % (TURN * 5);
		hair.fast = (hair.fast + fast * (2.5 + 2.4 * gust)) % TURN;

		let closed = 0;
		if (lids.wait > 0) {
			lids.wait -= dt / wanted.blink.pause;
			lids.time = 0;
		} else {
			// Always long enough to be seen, and never as if falling asleep
			lids.time += dt * Math.min(Math.max(wanted.blink.speed, 0.25), 2.5);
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

/** Lengths of the line through the body, as parts of the way from the feet to the neck. */
function lineOf({ feet, waist, chest, neck, head = neck, knees = feet, hips = waist }) {
	const points = [feet, knees, hips, waist, chest, neck, head];
	const starts = [0];
	for (let i = 1; i < points.length; i++) starts.push(starts[i - 1] + Math.hypot(points[i][0] - points[i - 1][0], points[i][1] - points[i - 1][1]));
	const whole = Math.max(starts[5], 1);
	return { points, starts: starts.map((n) => n / whole), whole };
}

/**
 * How far the body moves a point of the picture, the same as in character_motion.frag. For what is
 * a layer of its own, like a cigarette. Not for spots at the edge of the picture. "points" are feet, knees,
 * hips, waist, chest, neck, head, half of the chest ("width") and its direction ("across"), and how strong
 * this character sways, moves its legs and breathes.
 */
export function bodyOffset([x, y], points, body, step) {
	const { feet, waist, chest, neck, head: skull = neck, width, across, sway, legs, breathing } = points;
	const upTo = (n, most) => n / Math.pow(1 + Math.pow(n / most, 4), 0.25);
	const lean = body[0] * sway;
	const head = upTo(body[2] * sway, 3);
	const air = upTo(body[3] * breathing, 3);
	const [hip, knee, dip] = [body[1], ...step].map((n) => n * legs);
	const dot = (ax, ay, bx, by) => ax * bx + ay * by;
	const bell = (n) => Math.exp(-n * n);
	const torso = Math.max(Math.hypot(neck[0] - waist[0], neck[1] - waist[1]), 1);

	const line = lineOf(points);
	const belt = Math.min(Math.max(line.starts[3], 0.1), 0.95);
	const swing = (n) => lean * 0.05 * Math.pow(n, 1.5)
		+ (hip * 0.045 * bell((n - line.starts[2]) / 0.24) + knee * 0.035 * bell((n - line.starts[1]) / 0.2)) * smoothstep(0, 0.3, n);
	const base = [0, 0];
	const sum = [0, 0, 0, 0];
	for (let i = 0; i < 6; i++) {
		const [a, b] = [line.points[i], line.points[i + 1]];
		const long = Math.hypot(b[0] - a[0], b[1] - a[1]);
		if (long < 1) continue;
		const way = [(b[0] - a[0]) / long, (b[1] - a[1]) / long];
		const along = dot(x - a[0], y - a[1], ...way);
		const on = Math.min(Math.max(along, 0), long);
		const away = Math.hypot(x - a[0] - way[0] * on, y - a[1] - way[1] * on) / torso;
		const near = Math.min(long / torso * 5, 1) / Math.pow(away * away + 0.01, 2);
		const height = Math.min(Math.max(line.starts[i] + along / line.whole, 0), 1.5);
		const before = swing(line.starts[i]);
		const [here, end] = [swing(height) - before, swing(line.starts[i + 1]) - before].map((n) => n * torso);
		sum[0] += near * (base[0] - way[1] * here);
		sum[1] += near * (base[1] + way[0] * here);
		sum[2] += near * height;
		sum[3] += near;
		base[0] -= way[1] * end;
		base[1] += way[0] * end;
	}
	const [swayX, swayY, height] = sum.map((n) => n / Math.max(sum[3], 1e-9));
	const tall = Math.max(Math.hypot(neck[0] - feet[0], neck[1] - feet[1]), 1);
	const down = torso * dip * 0.016 * smoothstep(0, belt * 0.8, height) / tall;

	const spine = [(neck[0] - waist[0]) / torso, (neck[1] - waist[1]) / torso];
	const along = (height - belt) / (1 - belt);
	const bent = [skull[0] - neck[0], skull[1] - neck[1]];
	const reach = Math.hypot(...bent);
	const above = reach > 1
		? smoothstep(-0.2, 1.6, dot(x - neck[0], y - neck[1], ...bent) / (reach * reach)) * smoothstep(0.85, 1.15, along)
		: smoothstep(0.98, 1.5, along);
	const beside = Math.pow(x - neck[0], 2) + Math.pow(y - neck[1], 2);
	const turn = head * 0.04 * above / (1 + beside / (torso * torso * 0.64));
	const lift = torso * air * 0.029 * smoothstep(0.05, 0.8, along) * (1 - 0.4 * smoothstep(0.95, 1.5, along));
	const out = dot(x - chest[0], y - chest[1], ...across);
	const far = Math.abs(out) / Math.max(width, 1);
	const ribs = bell(dot(x - chest[0], y - chest[1], across[1], -across[0]) / torso / 0.32);
	const wide = width * Math.min(far, 1) * (1 - smoothstep(1, 2.2, far)) * Math.sign(out) * ribs * air * 0.024;
	const offset = [
		swayX - (neck[0] - feet[0]) * down - (y - neck[1]) * turn + spine[0] * lift + across[0] * wide,
		swayY - (neck[1] - feet[1]) * down + (x - neck[0]) * turn + spine[1] * lift + across[1] * wide,
	];
	const less = Math.pow(1 + Math.pow(Math.hypot(...offset) / (torso * 0.2), 4), -0.25); // atMost
	return offset.map((n) => n * less);
}
