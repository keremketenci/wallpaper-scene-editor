// "Position X" and "Position Y" settings: at 0 and 100 the part touches the edges of the screen, 0 is on
// the left and at the bottom.
const spot = [50, 50];

function moved(changed) {
	['@partposx', '@partposy'].forEach((name, i) => {
		if (changed.hasOwnProperty(name)) spot[i] = Number(changed[name]) || 0;
	});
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

