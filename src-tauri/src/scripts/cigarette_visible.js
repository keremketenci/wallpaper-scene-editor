'use strict';
// Shown only for its own "Character" value and while "Cigarette" is on.
let character;
let cigarette = true;
export function applyUserProperties(properties) {
	if (properties.hasOwnProperty('character')) character = String(properties.character);
	if (properties.hasOwnProperty('cigarette')) cigarette = properties.cigarette;
}
export function update(value) {
	return cigarette && character === '%s';
}
