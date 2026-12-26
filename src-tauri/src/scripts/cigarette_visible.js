'use strict';
// Shown only for its own version and while its "Cigarette" setting is on.
const SETTING = '%setting';
export function update(value) {
	const character = shared.character; // see characters_change.js
	const on = engine.userProperties[SETTING];
	return (on === undefined ? SETTING === 'cigarette' : on === true) && character === '%s';
}
