'use strict';
// "Position X", "Position Y" and "Size" of each version. Written by Wallpaper Scene Editor.
// All characters are below this layer. The top middle of the picture stays where it is when the
// size changes, so a smaller character shows its feet.
// Top middle, width and height of each picture at size 1
const TOP = %s;
const SCREEN = { x: 1920, y: 1080 };
// Wallpaper Engine fills the screen with the scene, so an ultrawide one would cut off the top and the bottom.
// There the scene is shown smaller instead, with more of the background at both sides. The other scripts
// read from "shared" how wide the part is that can be seen.
let smaller = false;
function fit(place) {
	const screen = engine.screenResolution;
	let wide = screen.x / screen.y / (SCREEN.x / SCREEN.y);
	// The end of a picture that reaches a side of the scene is cut off there: it must not be seen
	const cut = place && (place[0] - place[2] / 2 <= 0.5 || place[0] + place[2] / 2 >= SCREEN.x - 0.5);
	// 1366x768 and the like are only a little wider
	if (cut || !(wide > 1.01 && wide < 10)) wide = 1;
	shared.screenWidth = SCREEN.x * wide;
	if (wide === 1 && !smaller) return;
	const camera = thisScene.getCameraTransforms();
	if (Math.abs(camera.zoom * wide - 1) > 0.0001) {
		camera.zoom = 1 / wide;
		thisScene.setCameraTransforms(camera);
	}
	smaller = wide !== 1;
}
// What stays on the screen at the ends of the sliders
const LEFT_OVER = 140;
// 0 is the place set in the program, -100 and 100 are the ends. Every part of the slider does something.
function part(slider, down, up) {
	const n = Math.max(-100, Math.min(100, slider || 0)) / 100;
	return n * (n < 0 ? Math.max(down, 100) : Math.max(up, 100));
}
// The category "Mouse Reaction": the character moves a little away from the mouse, as if it stood in
// front of the background. In pixels of the screen, with the mouse at its edge
const REACH = { x: 40, y: 20 };
const reaction = { x: 0, y: 0 };
// The end of a picture that reaches the edge of the screen is cut off there: it must not be seen
function within(way, low, high, end) {
	if (low <= 0.5) way = Math.min(way, Math.max(0, -low));
	if (high >= end - 0.5) way = Math.max(way, Math.min(0, end - high));
	return way;
}
function react(settings, left, bottom, width, height, beside) {
	const strength = settings.mousereaction === true ? Number(settings.mousereactionstrength) || 1 : 0;
	const speed = Number(settings.mousereactionspeed) || 1;
	const part = 1 - Math.exp(-3.5 * speed * Math.min(engine.frametime, 0.1));
	const mouse = input.cursorWorldPosition;
	const wide = SCREEN.x + beside * 2;
	const places = { x: (mouse.x + beside) / wide, y: mouse.y / SCREEN.y };
	for (const way of ['x', 'y']) {
		const at = Math.max(-1, Math.min(1, places[way] * 2 - 1)) || 0;
		reaction[way] += (-at * REACH[way] * strength - reaction[way]) * part;
	}
	return [
		within(reaction.x, left + beside, left + beside + width, wide),
		within(reaction.y, bottom, bottom + height, SCREEN.y),
	];
}
export function update(value) {
	const settings = engine.userProperties;
	const id = shared.character; // see characters_change.js
	const place = TOP[id];
	fit(place);
	value.x = value.y = 0;
	if (!place) return value;
	const size = settings['charactersize' + id] > 0 ? settings['charactersize' + id] : 1;
	const [x, top, width, height] = [place[0], place[1], place[2] * size, place[3] * size];
	// What an ultrawide screen shows at each side of the scene
	const beside = (shared.screenWidth - SCREEN.x) / 2;
	// From only the right edge on the screen to only the left edge
	const moveX = part(settings['characterposx' + id], beside + x + width / 2 - LEFT_OVER, beside + SCREEN.x - LEFT_OVER - x + width / 2);
	// From only the top on the screen to the feet in the middle of it, or the whole character at the top
	const feet = Math.max(SCREEN.y / 2, SCREEN.y - height);
	const moveY = part(settings['characterposy' + id], top - LEFT_OVER, feet - (top - height));
	const [reactX, reactY] = react(settings, x + moveX - width / 2, top + moveY - height, width, height, beside);
	value.x = x * (1 - size) + moveX + reactX;
	value.y = top * (1 - size) + moveY + reactY;
	return value;
}
