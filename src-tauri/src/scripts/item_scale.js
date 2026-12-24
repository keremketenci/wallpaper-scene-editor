'use strict';
// "Cigarette size" of one "Character" value. Written by Wallpaper Scene Editor.
const ID = '%id', SCALE = [%scale];
export function update(value) {
	const size = engine.userProperties['cigarettesize' + ID] || 1;
	value.x = value.z = SCALE[0] * size;
	value.y = SCALE[1] * size;
	return value;
}
