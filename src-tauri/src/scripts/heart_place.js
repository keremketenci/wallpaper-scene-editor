function middle() {
	// Without the beat and the glow. At the edge of the screen it moves away a little while it is larger
	const area = engine.canvasSize, w = 78 * size, h = 67 * size, more = 1 + 0.16 * beat;
	const x = middleAt(spot[0], w, area.x), y = middleAt(spot[1], h, area.y);
	return new Vec3(onScreen(x, w * more, area.x), onScreen(y, h * more, area.y), 0);
}
