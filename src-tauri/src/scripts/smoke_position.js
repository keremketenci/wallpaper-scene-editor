'use strict';
// Smoke position per "Character" value. Written by Wallpaper Scene Editor.
const SMOKE = %s;
let base;
let current;
let cigarette = true;
export function init(value) {
	base = new Vec3(value.x, value.y, value.z);
}
export function applyUserProperties(properties) {
	if (properties.hasOwnProperty('character')) current = String(properties.character);
	if (properties.hasOwnProperty('cigarette')) cigarette = properties.cigarette;
}
export function update(value) {
	const p = SMOKE[current];
	value.x = p ? p[0] : base.x;
	value.y = p ? p[1] : base.y;
	// no cigarette, no smoke: move it far below the screen
	if (!cigarette) value.y = -5000;
	return value;
}
