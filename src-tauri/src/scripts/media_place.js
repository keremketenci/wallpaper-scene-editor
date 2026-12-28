function onLeft() {
	if (direction) return direction === LEFT_TO_RIGHT;
	return spot[0] <= 50;
}

/** The width changes with the song, the side of the card at the edge of the screen stays. */
function middle() {
	const s = SCALE * size, area = engine.canvasSize;
	return new Vec3(middleAt(spot[0], width * s / 2, area.x), middleAt(spot[1], box.h * s / 2, area.y), 0);
}
