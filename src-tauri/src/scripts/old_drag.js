// Dragging with the left mouse button. If several parts are under the cursor, only the one with
// the highest PRIORITY moves. Needs: PRIORITY, LOCK, inside(point), moveBy(dx, dy), dropped().
let locked = false;
let last = null;

export function cursorDown(event) {
	const p = event.worldPosition;
	if (locked || !inside(p)) return;
	const other = shared.drag;
	if (other && Date.now() - other.time < 100 && other.priority > PRIORITY) return;
	shared.drag = { priority: PRIORITY, time: Date.now() };
	last = { x: p.x, y: p.y };
}

export function cursorMove(event) {
	if (!last) return;
	if (locked || shared.drag.priority !== PRIORITY) {
		last = null;
		return;
	}
	const p = event.worldPosition;
	moveBy(p.x - last.x, p.y - last.y);
	last = { x: p.x, y: p.y };
}

export function cursorUp() {
	if (last) dropped();
	last = null;
}
