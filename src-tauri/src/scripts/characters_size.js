'use strict';
// "Size" of each "Character" value. Written by Wallpaper Scene Editor.
export function update(value) {
	const settings = engine.userProperties;
	const size = settings['charactersize' + settings.character];
	value.x = value.y = value.z = size > 0 ? size : 1;
	return value;
}
