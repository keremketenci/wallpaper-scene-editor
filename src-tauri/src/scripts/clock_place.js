// Half of the width of a short date
const LEAST = { [CLASSIC]: 130, [MINIMAL]: 100, [DIGITAL]: 120 };

/** Half of the width and height. */
function half() {
	let w = 200;
	for (const line of lines) if (line.text) w = Math.max(w, line.size.x);
	return [w / 4 * size, 65 * size];
}

function inside(p) {
	const [w, h] = half();
	return Math.abs(p.x - position.x) <= w && Math.abs(p.y - position.y) <= h;
}

function middle() {
	const area = engine.canvasSize, [w, h] = half();
	return { x: middleAt(spot[0], w, area.x, LEAST[style] * size), y: middleAt(spot[1], h, area.y) };
}

function moveBy(dx, dy) {
	const area = engine.canvasSize, [w, h] = half();
	spot = [partAt(position.x + dx, w, area.x, LEAST[style] * size), partAt(position.y + dy, h, area.y)];
	position = middle();
}
