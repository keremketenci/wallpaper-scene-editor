'use strict';
// Smoke position per "Character" value. Written by Wallpaper Scene Editor.
// For a cigarette that is a layer of its own also: the end in the mouth, how far its sliders move it
// to the left, right, down and up, and 1 if it has its own switch. The smoke follows its settings.
const SMOKE = %s;
let base, last;
export function init(value) {
	base = new Vec3(value.x, value.y, value.z);
}
function part(slider, down, up) {
	return (slider || 0) / 100 * (slider < 0 ? down : up);
}
export function update(value) {
	const settings = engine.userProperties;
	const id = shared.character || settings.character;
	const p = SMOKE[id];
	value.x = p ? p[0] : base.x;
	value.y = p ? p[1] : base.y;
	if (p && p.length > 2) {
		const size = settings['cigarettesize' + id] || 1;
		const x = (p[0] - p[2]) * size, y = (p[1] - p[3]) * size;
		const turn = (settings['cigaretteangle' + id] || 0) * (x < 0 ? -1 : 1) * Math.PI / 180;
		value.x = p[2] + part(settings['cigaretteposx' + id], p[4], p[5]) + x * Math.cos(turn) - y * Math.sin(turn);
		value.y = p[3] + part(settings['cigaretteposy' + id], p[6], p[7]) + x * Math.sin(turn) + y * Math.cos(turn);
	}
	// Along with the breathing and swaying character, see characters_motion.js
	const shift = shared.characterShift;
	if (shift) {
		value.x += shift.x;
		value.y += shift.y;
	}
	// No character or no cigarette, no smoke: move it far below the screen. Also while the character fades out and in
	const on = id !== 'none' && (p && p[8] ? settings['cigaretteshow' + id] : settings.cigarette !== false);
	if (!on || shared.characterFading) value.y = -5000;
	// The smoke is one long ribbon: after a jump it would reach across the screen, so start again
	// The layer above moves with the character
	const parent = thisLayer.getParent();
	const x = parent ? parent.origin.x + value.x * parent.scale.x : value.x;
	const y = parent ? parent.origin.y + value.y * parent.scale.y : value.y;
	if (last && Math.hypot(x - last.x, y - last.y) > 40) {
		thisLayer.stop();
		thisLayer.play();
	}
	last = { x, y };
	return value;
}
