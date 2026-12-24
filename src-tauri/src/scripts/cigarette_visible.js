'use strict';
// Shown only for its own "Character" value and while its "Cigarette" setting is on.
const SETTING = '%setting';
let chosen;
let cigarette = SETTING === 'cigarette';
export function applyUserProperties(properties) {
	if (properties.hasOwnProperty('character')) chosen = String(properties.character);
	if (properties.hasOwnProperty(SETTING)) cigarette = properties[SETTING];
}
export function update(value) {
	const character = shared.character || chosen; // see characters_change.js
	return cigarette && character === '%s';
}
