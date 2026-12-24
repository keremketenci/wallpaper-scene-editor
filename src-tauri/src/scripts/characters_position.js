'use strict';
// "Position X", "Position Y" and "Size" of each "Character" value. Written by Wallpaper Scene Editor.
// All characters are below this layer. The top middle of the picture stays where it is when the
// size changes, so a smaller character shows its feet.
// Top middle, width and height of each picture at size 1
const TOP = %s;
const SCREEN = { x: 1920, y: 1080 };
// What stays on the screen at the ends of the sliders
const LEFT_OVER = 140;
// 0 is the place set in the program, -100 and 100 are the ends. Every part of the slider does something.
function part(slider, down, up) {
	const n = Math.max(-100, Math.min(100, slider || 0)) / 100;
	return n * (n < 0 ? Math.max(down, 100) : Math.max(up, 100));
}
export function update(value) {
	const settings = engine.userProperties;
	const id = shared.character || settings.character; // see characters_change.js
	const place = TOP[id];
	value.x = value.y = 0;
	if (!place) return value;
	const size = settings['charactersize' + id] > 0 ? settings['charactersize' + id] : 1;
	const [x, top, width, height] = [place[0], place[1], place[2] * size, place[3] * size];
	// From only the right edge on the screen to only the left edge
	const moveX = part(settings['characterposx' + id], x + width / 2 - LEFT_OVER, SCREEN.x - LEFT_OVER - x + width / 2);
	// From only the top on the screen to the feet in the middle of it, or the whole character at the top
	const feet = Math.max(SCREEN.y / 2, SCREEN.y - height);
	const moveY = part(settings['characterposy' + id], top - LEFT_OVER, feet - (top - height));
	value.x = x * (1 - size) + moveX;
	value.y = top * (1 - size) + moveY;
	return value;
}
