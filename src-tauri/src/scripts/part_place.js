// "Position X" and "Position Y" settings: at 0 and 100 the part touches the edges of the screen, 0 is on
// the left and at the bottom. Wallpaper Engine keeps settings when the computer restarts, but often loses
// localStorage. So a dragged part stays where it is until then, or until one of the settings changes.
const SLIDERS = ['@partposx', '@partposy'];
let spot = [50, 50];

function sliders() {
	return SLIDERS.map((name) => Math.min(Math.max(Number(engine.userProperties[name]) || 0, 0), 100));
}

function restore() {
	const stored = localStorage.get(STORE), set = sliders();
	const valid = stored && stored.spot && String(stored.sliders) === String(set);
	if (stored && !valid) localStorage.delete(STORE);
	spot = valid ? [stored.spot[0], stored.spot[1]] : set;
}

function dropped() {
	localStorage.set(STORE, { spot, sliders: sliders() });
}

/** So that something `half` * 2 large does not leave the screen. */
function onScreen(middle, half, end) {
	return half * 2 >= end ? end / 2 : Math.min(Math.max(middle, half), end - half);
}

/** Its middle for a setting. With a `least` size the middle is the same for a longer text. */
function middleAt(part, half, end, least = half) {
	least = Math.min(least, half);
	return onScreen(least + (end - 2 * least) * part / 100, half, end);
}

/** The setting for its middle. */
function partAt(middle, half, end, least = half) {
	if (half * 2 >= end) return 50;
	if (middle <= half) return 0;
	if (middle >= end - half) return 100;
	least = Math.min(least, half);
	return (middle - least) / (end - 2 * least) * 100;
}

