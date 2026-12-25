'use strict';
// Shows the picture that is chosen with "Remove character", "Character", "Pose" and "Version", or with the
// category "Change Automatically" another one after some time or at every start. Written by Wallpaper Scene
// Editor. The other scripts read from "shared" which one is shown.
// The layer of each version, by its number
const LAYERS = %s;
// The setting with the poses of each character; for each pose the setting with its versions, and their numbers
const CHOICES = %choices;
const FADE = 0.6;
let layers = {}, children = [];
let shown = null; // nothing yet
let light = 1, wait = 0;
let chosen, picked, started; // chosen: also while the character is removed
// The number of the current period. It only depends on the clock, so all screens show the same one
// and it is still the same after a restart.
function period(change) {
	const minutes = Number(change);
	if (!(minutes > 0)) return 'start';
	const now = new Date();
	return Math.floor((now.getTime() / 60000 - now.getTimezoneOffset()) / minutes);
}
function shuffled(list, seed) {
	const order = list.slice();
	for (let i = order.length - 1; i > 0; i--) {
		seed = (seed + 0x6D2B79F5) | 0;
		let n = Math.imul(seed ^ (seed >>> 15), 1 | seed);
		n = (n + Math.imul(n ^ (n >>> 7), 61 | n)) ^ n;
		const k = ((n ^ (n >>> 14)) >>> 0) % (i + 1);
		[order[i], order[k]] = [order[k], order[i]];
	}
	return order;
}
// Everyone has a turn before somebody comes again, and never twice in a row
function turn(list, number, random) {
	const count = list.length;
	if (!random || count < 3) return list[number % count];
	const round = Math.floor(number / count);
	const order = shuffled(list, round), before = shuffled(list, round - 1);
	if (order[0] === before[count - 1]) [order[0], order[1]] = [order[1], order[0]];
	return order[number % count];
}
function atStart(list, random) {
	if (list.includes(started)) return started;
	const last = localStorage.get('character');
	const others = list.filter((id) => id !== last);
	if (random) started = others.length ? others[Math.floor(Math.random() * others.length)] : list[0];
	else started = list[(list.indexOf(last) + 1) % list.length];
	localStorage.set('character', started);
	return started;
}
// What is remembered may be gone after a change in the program: then the first one
function chosenBy(settings) {
	if (settings.removecharacter === true) return 'none';
	const [poseSetting, poses] = CHOICES[settings.charactername] || Object.values(CHOICES)[0];
	const [versionSetting, versions] = poses[settings[poseSetting]] || Object.values(poses)[0];
	const id = String(settings[versionSetting]);
	return versions.includes(id) ? id : versions[0];
}
function wanted(settings) {
	const list = Object.keys(LAYERS).filter((id) => settings['characterchange' + id] !== false);
	const now = period(settings.characterchange);
	// Picked by hand: stays until the next change
	if (picked && picked.now === undefined) picked.now = now;
	if (picked && picked.now === now) return picked.id;
	if (!list.length) return chosen;
	const random = settings.characterchangerandom !== false;
	return now === 'start' ? atStart(list, random) : turn(list, now, random);
}
export function applyUserProperties(properties) {
	if (properties.hasOwnProperty('characterchange')) picked = started = undefined;
}
export function init() {
	for (const id in LAYERS) layers[id] = thisScene.getLayerByID(String(LAYERS[id]));
	children = thisLayer.getChildren().filter((layer) => layer.alpha !== undefined).map((layer) => ({ layer, alpha: layer.alpha }));
	shared.character = chosenBy(engine.userProperties || {});
}
function show(id) {
	shown = id;
	shared.character = id;
}
export function update(value) {
	const settings = engine.userProperties;
	const now = chosenBy(settings);
	// "Remove character" hides them all, whatever the category says. Afterwards the one from before is back
	const gone = now === 'none';
	if (!gone) {
		if (chosen !== undefined && chosen !== now) picked = { id: now };
		chosen = now;
	}
	const on = !gone && settings.characterchange !== undefined && settings.characterchange !== 'off';
	const id = on ? wanted(settings) : now;
	const before = light;
	if (!on || shown === null || shown === 'none' || (picked && picked.id === id)) {
		if (id !== shown) show(id);
		light = 1;
	} else if (id !== shown) {
		light = Math.max(0, light - engine.frametime / FADE);
		if (light === 0) {
			show(id);
			wait = 3; // the other scripts move everything to its place first
		}
	} else if (wait > 0) {
		wait--;
	} else {
		light = Math.min(1, light + engine.frametime / FADE);
	}
	for (const key in layers) {
		const layer = layers[key];
		if (layer && layer.visible !== (key === shown)) layer.visible = key === shown;
	}
	shared.characterFading = light < 1;
	if (light !== before) for (const { layer, alpha } of children) layer.alpha = alpha * light * light * (3 - 2 * light);
	return value;
}
