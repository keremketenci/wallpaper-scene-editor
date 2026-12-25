'use strict';
// The category "Change Automatically": shows another character after some time or at every start.
// Written by Wallpaper Scene Editor. The other scripts read from "shared" which one is shown.
// The layer of each "Character" value
const LAYERS = %s;
const FADE = 0.6;
let layers = {}, children = [];
let shown = null; // null: the setting "Character" decides, as if this script was not there
let light = 1, wait = 0;
let chosen, picked, started;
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
function wanted(settings) {
	const list = Object.keys(LAYERS).filter((id) => settings['characterchange' + id] !== false);
	const now = period(settings.characterchange);
	// Picked by hand: stays until the next change
	if (picked && picked.now === undefined) picked.now = now;
	if (picked && picked.now === now) return picked.id;
	if (!list.length) return String(settings.character);
	const random = settings.characterchangerandom !== false;
	return now === 'start' ? atStart(list, random) : turn(list, now, random);
}
export function applyUserProperties(properties) {
	if (properties.hasOwnProperty('characterchange')) picked = started = undefined;
	if (properties.hasOwnProperty('character')) {
		const id = String(properties.character);
		if (chosen !== undefined && chosen !== id) picked = { id };
		chosen = id;
	}
}
export function init() {
	for (const id in LAYERS) layers[id] = thisScene.getLayerByID(String(LAYERS[id]));
	children = thisLayer.getChildren().filter((layer) => layer.alpha !== undefined).map((layer) => ({ layer, alpha: layer.alpha }));
}
function show(id) {
	shown = id;
	shared.character = id === null ? undefined : id;
}
export function update(value) {
	const settings = engine.userProperties;
	// "No character" hides them all, whatever the category says
	const on = settings.character !== 'none' && settings.characterchange !== undefined && settings.characterchange !== 'off';
	if (!on && shown === null) return value;
	const id = on ? wanted(settings) : String(settings.character);
	const before = light;
	if (!on || shown === null || (picked && picked.id === id)) {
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
	if (!on) show(null);
	return value;
}
