'use strict';
// Breathing, sway, hair and blinking of the chosen character. Written by Wallpaper Scene Editor.
//#include motion_state.js
// For each version: how fast it moves, and what its cigarette follows: the mouth and the points
// of the body in pixels of the picture, and the scale of the picture. How strong it moves is told to the
// effect. The settings in Wallpaper Engine change these values: 1 leaves them as they are.
const CHARACTERS = %s;
const EFFECT = 'Character motion';
const next = createMotion();
// Another one is loaded when another version is shown, see characters_change.js
let materials = [], known;
function findMaterials() {
	known = shared.charactersLoaded;
	materials = [];
	for (const layer of thisLayer.getChildren()) {
		// The one before is hidden, but still there until the end of this frame
		if (!layer.visible) continue;
		const effect = layer.getEffect && layer.getEffect(EFFECT);
		if (effect) materials.push(effect.getMaterial(0));
	}
}
export function update(value) {
	if (known !== shared.charactersLoaded) findMaterials();
	const settings = engine.userProperties;
	const { speeds = {}, mouth, steady, covered = [] } = CHARACTERS[shared.character] || {};
	const on = settings.charactermotion !== false;
	const setting = (name) => { const n = Number(settings['motion' + name]); return n > 0 ? n : 1; };
	const part = (name) => ({
		strength: on && settings['motion' + name] ? setting(name + 'strength') : 0,
		speed: setting(name + 'speed') * (speeds[name] || 1),
	});
	const now = next(engine.frametime, {
		sway: part('sway'),
		legs: part('legs'),
		breathing: part('breathing'),
		hair: Object.assign(part('hair'), { waves: setting('hairwaves') }),
		blink: Object.assign(part('blink'), { pause: setting('blinkpause') * (speeds.pause || 1) }),
		steady: settings.motionrhythm === 'steady' || (settings.motionrhythm !== 'random' && !!steady),
	});
	// Behind a blindfold nobody sees it, and the lids would be drawn over it
	const hidden = covered.some((name) => settings[name] !== false);
	for (const material of materials) {
		material.body = new Vec4(...now.body);
		material.step = new Vec2(...now.step);
		material.wind = new Vec4(...now.wind);
		material.blink = hidden ? 0 : now.blink;
	}
	const [x, y] = mouth ? bodyOffset(mouth.at, mouth, now.body, now.step) : [0, 0];
	shared.characterShift = { x: x * (mouth ? mouth.scale : 0), y: -y * (mouth ? mouth.scale : 0) };
	return value;
}
