// Half of the width of a short date
const LEAST = { [CLASSIC]: 130, [MINIMAL]: 100, [DIGITAL]: 120 };

function middle() {
	let w = 200;
	for (const line of lines) if (line.text) w = Math.max(w, line.size.x);
	const area = engine.canvasSize;
	return new Vec3(middleAt(spot[0], w / 4 * size, area.x, LEAST[style] * size), middleAt(spot[1], 65 * size, area.y), 0);
}
