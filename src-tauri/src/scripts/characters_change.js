'use strict';
// Shows the picture that is chosen with "Remove character", "Character", "Version" and "Pose", or with the
// category "Change Automatically" another one after some time or at every start. Written by Wallpaper Scene
// Editor. The other scripts read from "shared" which one is shown.
// The layers of each version, by its number: the picture, then what it holds. Only those of the version
// that is shown are loaded: all of them together need far too much video memory. Wallpaper Engine publishes
// the files that are named below.
const LAYERS = %s;
// The setting with the versions of each character; for each version the setting with its poses, and their numbers
const CHOICES = %choices;
const FADE = 0.6;
let loaded = [], others = []; // others: below this layer all the time
let shown = null, coming = null; // nothing yet; the one that is loading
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
	const [versionSetting, versions] = CHOICES[settings.charactername] || Object.values(CHOICES)[0];
	const [poseSetting, poses] = versions[settings[versionSetting]] || Object.values(versions)[0];
	const id = String(settings[poseSetting]);
	return poses.includes(id) ? id : poses[0];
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
	others = thisLayer.getChildren().filter((layer) => layer.alpha !== undefined).map((layer) => ({ layer, alpha: layer.alpha }));
	shared.character = chosenBy(engine.userProperties || {});
}
// A new layer starts with the default values of the settings it follows, so give it the current ones
function current(part) {
	if (Array.isArray(part)) return part.map(current);
	if (!part || typeof part !== 'object') return part;
	const now = typeof part.user === 'string' ? engine.userProperties[part.user] : undefined;
	if (now !== undefined) return { user: part.user, value: now.x === undefined ? now : now.x + ' ' + now.y + ' ' + now.z };
	const copy = {};
	for (const key in part) copy[key] = current(part[key]);
	return copy;
}
// Loading a picture takes up to a second. Until then the one before stays
function load(id, fade) {
	const place = thisScene.getLayerIndex(thisLayer) + 1;
	// The picture is hidden for now; what it holds has a script that shows it with its version
	const layers = current(LAYERS[id] || []).map((layer, i) =>
		thisScene.createLayer(i ? layer : Object.assign(layer, { visible: false }), place + i));
	return { id, fade, time: 0, picture: layers[0], layers: layers.filter((layer) => layer).map((layer) => ({ layer, alpha: layer.alpha })) };
}
function destroy(layers) {
	for (const { layer } of layers) {
		layer.visible = false;
		thisScene.destroyLayer(layer);
	}
}
// A picture that is not loaded yet has a size of a few pixels
function ready({ picture, time }) {
	return !picture || (time > 0 && picture.size.x > 8) || time > 5;
}
function show() {
	destroy(loaded);
	loaded = coming.layers;
	if (coming.picture) coming.picture.visible = true;
	shown = shared.character = coming.id;
	shared.charactersLoaded = (shared.charactersLoaded || 0) + 1;
	coming = null;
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
	if (id !== (coming ? coming.id : shown)) {
		if (coming) destroy(coming.layers);
		// Only a change by itself fades out and in
		const fade = on && shown !== null && shown !== 'none' && !(picked && picked.id === id);
		coming = id === shown ? null : load(id, fade);
	}
	if (coming && ready(coming)) {
		if (coming.fade) light = Math.max(0, light - engine.frametime / FADE);
		if (!coming.fade || light === 0) {
			// The first one fades in
			light = coming.fade || shown === null ? 0 : 1;
			wait = 3; // the other scripts move everything to its place first
			show();
		}
	} else {
		if (coming) coming.time += engine.frametime;
		if (wait > 0) wait--;
		else light = Math.min(1, light + engine.frametime / FADE);
	}
	shared.characterFading = light < 1;
	if (light < 1 || light !== before) for (const { layer, alpha } of loaded.concat(others)) layer.alpha = alpha * light * light * (3 - 2 * light);
	return value;
}
