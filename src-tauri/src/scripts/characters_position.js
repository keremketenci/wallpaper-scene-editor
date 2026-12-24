'use strict';
// "Position X", "Position Y" and "Size" of each "Character" value. Written by Wallpaper Scene Editor.
// All characters are below this layer. The top middle of the picture stays where it is when the
// size changes, so a smaller character shows its feet.
const TOP = %s;
export function update(value) {
	const settings = engine.userProperties;
	const id = settings.character;
	const top = TOP[id];
	const size = settings['charactersize' + id];
	const less = top && size > 0 ? 1 - size : 0;
	value.x = (top ? top[0] * less : 0) + (settings['characterx' + id] || 0);
	value.y = (top ? top[1] * less : 0) + (settings['charactery' + id] || 0);
	return value;
}
