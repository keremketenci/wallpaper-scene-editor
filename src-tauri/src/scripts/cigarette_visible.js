'use strict';
// Shown only for its own version and while its "Cigarette" setting is on.
const SETTING = '%setting';
let cigarette = SETTING === 'cigarette';
export function applyUserProperties(properties) {
	if (properties.hasOwnProperty(SETTING)) cigarette = properties[SETTING];
}
export function update(value) {
	const character = shared.character; // see characters_change.js
	return cigarette && character === '%s';
}
