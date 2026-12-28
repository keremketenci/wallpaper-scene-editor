function onLeft() {
	if (direction) return direction === LEFT_TO_RIGHT;
	return spot[0] <= 50;
}

/** The width changes with the song, the side of the card at the edge of the screen stays. */
function middle() {
	const s = SCALE * size, w = width * s / 2, h = box.h * s / 2, area = engine.canvasSize;
	return { x: middleAt(spot[0], w, area.x), y: middleAt(spot[1], h, area.y), w, h };
}
