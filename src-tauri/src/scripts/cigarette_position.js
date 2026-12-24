'use strict';
// Moves the cigarette of the picture along with the breathing and swaying character, see
// characters_motion.js. Written by Wallpaper Scene Editor.
let place;
export function init(value) {
	place = { x: value.x, y: value.y };
}
export function update(value) {
	const shift = shared.characterShift || { x: 0, y: 0 };
	value.x = place.x + shift.x;
	value.y = place.y + shift.y;
	return value;
}
