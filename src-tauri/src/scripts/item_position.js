'use strict';
// "Cigarette position X", "Y", "size" and "angle" of one "Character" value. It turns around the end
// in the mouth. Written by Wallpaper Scene Editor.
const ID = '%id';
// The end in the mouth, the way from there to the middle of the picture, and where it points to
const START = [%start], MIDDLE = [%middle], ANGLE = %angle;
export function update(value) {
	const settings = engine.userProperties;
	const size = settings['cigarettesize' + ID] || 1;
	// Higher always means up, on whichever side of the face it is
	const turn = (settings['cigaretteangle' + ID] || 0) * (Math.cos(ANGLE) < 0 ? -1 : 1);
	const angle = ANGLE + turn * Math.PI / 180;
	const x = MIDDLE[0] * size, y = MIDDLE[1] * size;
	value.x = START[0] + (settings['cigarettex' + ID] || 0) + x * Math.cos(angle) - y * Math.sin(angle);
	value.y = START[1] + (settings['cigarettey' + ID] || 0) + x * Math.sin(angle) + y * Math.cos(angle);
	return value;
}
