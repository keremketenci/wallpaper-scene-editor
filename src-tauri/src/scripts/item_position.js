'use strict';
// "Cigarette position X", "Y", "size" and "angle" of one "Character" value. It turns around the end
// in the mouth. Written by Wallpaper Scene Editor.
const ID = '%id';
// The end in the mouth, the way from there to the middle of the picture, and where it points to
const START = [%start], MIDDLE = [%middle], ANGLE = %angle;
// From the mouth to the left, right, lower and upper edge of the character: the ends of the sliders
const WAY = [%way];
function part(slider, down, up) {
	return (slider || 0) / 100 * (slider < 0 ? down : up);
}
export function update(value) {
	const settings = engine.userProperties;
	const size = settings['cigarettesize' + ID] || 1;
	// Higher always means up, on whichever side of the face it is
	const turn = (settings['cigaretteangle' + ID] || 0) * (Math.cos(ANGLE) < 0 ? -1 : 1);
	const angle = ANGLE + turn * Math.PI / 180;
	const x = MIDDLE[0] * size, y = MIDDLE[1] * size;
	value.x = START[0] + part(settings['cigaretteposx' + ID], WAY[0], WAY[1]) + x * Math.cos(angle) - y * Math.sin(angle);
	value.y = START[1] + part(settings['cigaretteposy' + ID], WAY[2], WAY[3]) + x * Math.sin(angle) + y * Math.cos(angle);
	// Along with the breathing and swaying character, see characters_motion.js
	const shift = shared.characterShift;
	if (shift) {
		value.x += shift.x;
		value.y += shift.y;
	}
	return value;
}
