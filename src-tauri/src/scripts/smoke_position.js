'use strict';
// Smoke position per "Character" value. Written by Wallpaper Scene Editor.
// For a cigarette that was added, also the end in the mouth: the smoke follows its settings.
const SMOKE = %s;
let base;
export function init(value) {
	base = new Vec3(value.x, value.y, value.z);
}
export function update(value) {
	const settings = engine.userProperties;
	const id = settings.character;
	const p = SMOKE[id];
	value.x = p ? p[0] : base.x;
	value.y = p ? p[1] : base.y;
	if (p && p.length > 2) {
		const size = settings['cigarettesize' + id] || 1;
		const x = (p[0] - p[2]) * size, y = (p[1] - p[3]) * size;
		const turn = (settings['cigaretteangle' + id] || 0) * (x < 0 ? -1 : 1) * Math.PI / 180;
		value.x = p[2] + (settings['cigarettex' + id] || 0) + x * Math.cos(turn) - y * Math.sin(turn);
		value.y = p[3] + (settings['cigarettey' + id] || 0) + x * Math.sin(turn) + y * Math.cos(turn);
	}
	// no cigarette, no smoke: move it far below the screen
	if (settings.cigarette === false) value.y = -5000;
	return value;
}
