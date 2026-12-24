'use strict';
// Shown only for its own "Character" value and while its "Cigarette" setting is on.
const SETTING = '%setting';
let character;
let cigarette = SETTING === 'cigarette';
export function applyUserProperties(properties) {
	if (properties.hasOwnProperty('character')) character = String(properties.character);
	if (properties.hasOwnProperty(SETTING)) cigarette = properties[SETTING];
}
export function update(value) {
	return cigarette && character === '%s';
}
