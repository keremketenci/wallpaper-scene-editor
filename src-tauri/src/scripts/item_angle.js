'use strict';
// "Cigarette angle" of one "Character" value. Written by Wallpaper Scene Editor.
const ID = '%id', ANGLE = %angle;
export function update(value) {
	const turn = (engine.userProperties['cigaretteangle' + ID] || 0) * (Math.cos(ANGLE) < 0 ? -1 : 1);
	// In degrees here, unlike in the scene file
	value.z = ANGLE * 180 / Math.PI + turn;
	return value;
}
