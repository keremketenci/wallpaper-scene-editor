/** Half of the width and height, without the beat and the glow. */
function half() {
	return [78 * size, 67 * size];
}

function inside(p) {
	return Math.hypot(p.x - position.x, p.y - position.y) < 125 * size;
}

function middle() {
	const area = engine.canvasSize, [w, h] = half();
	return { x: middleAt(spot[0], w, area.x), y: middleAt(spot[1], h, area.y) };
}

function moveBy(dx, dy) {
	const area = engine.canvasSize, [w, h] = half();
	spot = [partAt(position.x + dx, w, area.x), partAt(position.y + dy, h, area.y)];
	position = middle();
}
