//! What is on the screen besides the characters: clock, media display, heart, audio bars, mouse trail
//! and the background color. Also how the character reacts to the mouse, see `characters_position.js`.
//!
//! The values here are the normal ones of the wallpaper; Wallpaper Engine changes them on top. The
//! first versions of the wallpaper had no opacity, and the places of the parts were only in their scripts,
//! where Wallpaper Engine could not change them. `renew` brings such a wallpaper up to date.

use std::collections::BTreeMap;
use std::fs;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::choose::{REMOVE, WHO};
use crate::motion::make_room;
use crate::problem::{At, Result};
use crate::project::{Project, Wallpaper, order};

/// All settings the page shows.
const SETTINGS: [&str; 38] = [
    "backgroundcolor",
    "datetime", "datetimestyle", "datetimelanguage", "datetimecolor", "datetimesize", "datetimeopacity", "datetime24h",
    "datetimeseconds", "datetimelayer",
    "mediadisplay", "mediadisplaystyle", "mediadisplaydirection", "mediadisplaysize", "mediadisplayopacity",
    "mediadisplaycolormode", "mediadisplaycolor", "mediadisplaylayer",
    HEART_SWITCH, "heartcolor", "heartsize", "heartopacity", "heartlayer", HEART_BEAT,
    "audiobars", "audiobarside", "audiobarlayer", "audiobarcolor", "audiobaropacity", "audiobarcount",
    "audiobarspacing",
    "mousetrail", "mousetrailcolor", "mousetrailsize", "mousetraillength",
    "mousereaction", "mousereactionstrength", "mousereactionspeed",
];
/// The switch of the heart, and what it and its category were called until version 2.4.0, when it always beat with
/// the music.
const HEART_SWITCH: &str = "heart";
const OLD_HEART: [&str; 2] = ["audioresponsiveheart", "Audio Responsive Heart"];
/// Whether the heart beats with the music.
const HEART_BEAT: &str = "heartbeat";
/// An opacity, the setting it comes after and the switch of its part.
const OPACITIES: [(&str, &str, &str); 4] = [
    ("datetimeopacity", "datetimesize", "datetime"),
    ("mediadisplayopacity", "mediadisplaysize", "mediadisplay"),
    ("heartopacity", "heartsize", HEART_SWITCH),
    ("audiobaropacity", "audiobarcolor", "audiobars"),
];
/// The layers that can be moved: name of the part, of the layer and the start of its settings.
const MOVABLE: [(&str, &str, &str); 3] =
    [("clock", "Date/Time", "datetime"), ("media", "Media Display", "mediadisplay"), ("heart", "Heart", "heart")];
const BACKGROUND: &str = "groupbackground";
const MEDIA_COLOR_MODE: &str = "mediadisplaycolormode";
/// Until version 2.1.1 the place was the one of the layer in the scene. This counted up when it changed, so that
/// a script forgot where the part was dragged to before.
const PLACED: &str = "const PLACED = ";
/// Where the card of the first versions was; it did not read the place of its layer.
const FIRST_CORNER: &str = "64.00000 75.00000 0.00000";

/// Old and new text of a file or script.
type Edits = &'static [(&'static str, &'static str)];

const CLOCK: Edits = &[
    ("const STORE = 'clockPosition';\n", "const STORE = 'clockPosition';\nconst PLACED = 0;\n"),
    (
        "let lines, colons, position, opacity = 0;\n",
        "let lines, colons, position, opacity = 0;\n// The setting \"Opacity\"\nlet strength = 1;\n",
    ),
    ("localStorage.set(STORE, position);", "localStorage.set(STORE, { x: position.x, y: position.y, placed: PLACED });"),
    (
        "position = stored && isFinite(stored.x) && isFinite(stored.y) ? stored",
        "position = stored && isFinite(stored.x) && isFinite(stored.y) && (stored.placed || 0) === PLACED ? stored",
    ),
    (
        "size = Number(changed.datetimesize) || 1;\n",
        "size = Number(changed.datetimesize) || 1;\n\tif (has('datetimeopacity')) strength = Number(changed.datetimeopacity);\n",
    ),
    ("lines[i].alpha = opacity * LINES", "lines[i].alpha = opacity * strength * LINES"),
    ("colon.alpha = at < 0 ? 0 : opacity;", "colon.alpha = at < 0 ? 0 : opacity * strength;"),
];
const HEART: Edits = &[
    ("const STORE = 'heartPosition';\n", "const STORE = 'heartPosition';\nconst PLACED = 0;\n"),
    ("localStorage.set(STORE, position);", "localStorage.set(STORE, { x: position.x, y: position.y, placed: PLACED });"),
    (
        "position = stored && isFinite(stored.x) && isFinite(stored.y) ? stored",
        "position = stored && isFinite(stored.x) && isFinite(stored.y) && (stored.placed || 0) === PLACED ? stored",
    ),
];
const MEDIA: Edits = &[
    ("const STORE = 'mediaCorner';\n", "const STORE = 'mediaCorner';\nconst PLACED = 0;\n"),
    ("let style = CARD, direction = 0, size = 1;\n", "let style = CARD, direction = 0, size = 1, strength = 1;\n"),
    (
        "let corner = { x: 64, y: 75, right: false, top: false };\n",
        "let corner = { x: 64, y: 75, right: false, top: false, placed: PLACED };\n",
    ),
    ("y: y + (top ? m.h : -m.h), right, top };", "y: y + (top ? m.h : -m.h), right, top, placed: PLACED };"),
    ("\tlayer.alpha = alpha;\n", "\tlayer.alpha = alpha * strength;\n"),
    (
        "\tif (stored && isFinite(stored.x) && isFinite(stored.y)) corner = stored;\n",
        "\t// The place of the layer is the corner of the card\n\
         \tconst area = engine.canvasSize;\n\
         \tcorner = { x: value.x, y: value.y, right: value.x > area.x / 2, top: value.y > area.y / 2, placed: PLACED };\n\
         \tif (stored && isFinite(stored.x) && isFinite(stored.y) && (stored.placed || 0) === PLACED) corner = stored;\n",
    ),
    (
        "size = Number(changed.mediadisplaysize) || 1;\n",
        "size = Number(changed.mediadisplaysize) || 1;\n\
         \tif (changed.hasOwnProperty('mediadisplayopacity')) strength = Number(changed.mediadisplayopacity);\n",
    ),
    ("card.opacity = opacity;", "card.opacity = opacity * strength;"),
];
/// Dragging on the desktop, until version 2.1.1. Wallpaper Engine often forgot the place when the computer restarted.
const DRAG: &str = include_str!("scripts/old_drag.js");
const OLD_MOVE: &str = "\nfunction moveBy(dx, dy) {\n\
    \tconst area = engine.canvasSize;\n\
    \tposition = {\n\
    \t\tx: Math.min(Math.max(position.x + dx, 0), area.x),\n\
    \t\ty: Math.min(Math.max(position.y + dy, 0), area.y),\n\
    \t};\n}\n\nfunction dropped() {\n\
    \tlocalStorage.set(STORE, { x: position.x, y: position.y, placed: PLACED });\n}\n";
const OLD_INIT: &str = "\tconst stored = localStorage.get(STORE);\n\
    \tposition = stored && isFinite(stored.x) && isFinite(stored.y) && (stored.placed || 0) === PLACED ? stored : { x: value.x, y: value.y };\n";
const OLD_CHANGE: &str = "\tif (changed.hasOwnProperty(LOCK)) locked = changed[LOCK];\n";
const OLD_RETURN: &str = "\treturn new Vec3(position.x, position.y, 0);\n";
/// "Position X" and "Position Y" in Wallpaper Engine. `@part` is the start of the names of the settings.
const CLOCK_PLACE: Edits = &[
    ("const PRIORITY = 2;\nconst LOCK = 'lockdatetime';\nconst STORE = 'clockPosition';\n", ""),
    (DRAG, ""),
    ("let lines, colons, position, opacity = 0;\n", "let lines, colons, opacity = 0;\n"),
    (
        "function inside(p) {\n\tconst s = 0.5 * size;\n\tlet w = 200;\n\
         \tfor (const line of lines) if (line.alpha > 0.1) w = Math.max(w, line.size.x);\n\
         \treturn Math.abs(p.x - position.x) <= w / 2 * s && Math.abs(p.y - position.y) <= 130 * s;\n}\n",
        concat!(include_str!("scripts/part_place.js"), include_str!("scripts/clock_place.js")),
    ),
    (OLD_MOVE, ""),
    (OLD_INIT, ""),
    ("\tif (has(LOCK)) locked = changed[LOCK];\n", "\tmoved(changed);\n"),
    (OLD_RETURN, "\treturn middle();\n"),
];
const HEART_PLACE: Edits = &[
    ("const PRIORITY = 1;\nconst LOCK = 'lockheart';\nconst STORE = 'heartPosition';\n", ""),
    (DRAG, ""),
    ("let size = 1, position, material;\n", "let size = 1, material;\n"),
    (
        "function inside(p) {\n\treturn Math.hypot(p.x - position.x, p.y - position.y) < 125 * size;\n}\n",
        concat!(include_str!("scripts/part_place.js"), include_str!("scripts/heart_place.js")),
    ),
    (OLD_MOVE, ""),
    (OLD_INIT, ""),
    (OLD_CHANGE, "\tmoved(changed);\n"),
    (OLD_RETURN, "\treturn middle();\n"),
];
const MEDIA_PLACE: Edits = &[
    ("const PRIORITY = 3;\nconst LOCK = 'lockmediadisplay';\n", ""),
    ("const STORE = 'mediaCorner';\n", ""),
    (DRAG, ""),
    (
        "// The corner of the card that is nearest to the edge of the screen, so it stays when the width changes\n\
         let corner = { x: 64, y: 75, right: false, top: false, placed: PLACED };\n",
        "",
    ),
    (
        "function onLeft() {\n\tif (direction) return direction === LEFT_TO_RIGHT;\n\treturn !corner.right;\n}\n\n\
         function middle() {\n\tconst s = SCALE * size, w = width * s / 2, h = box.h * s / 2;\n\treturn {\n\
         \t\tx: limit(corner.x + (corner.right ? -w : w), w, Math.max(w, engine.canvasSize.x - w)),\n\
         \t\ty: limit(corner.y + (corner.top ? -h : h), h, Math.max(h, engine.canvasSize.y - h)),\n\t\tw, h,\n\t};\n}\n\n\
         function inside(p) {\n\tif (!box || opacity < 0.05) return false;\n\tconst m = middle();\n\
         \treturn Math.abs(p.x - m.x) <= m.w && Math.abs(p.y - m.y) <= m.h;\n}\n\n\
         function moveBy(dx, dy) {\n\tconst m = middle(), x = m.x + dx, y = m.y + dy;\n\
         \tconst right = x > engine.canvasSize.x / 2, top = y > engine.canvasSize.y / 2;\n\
         \tcorner = { x: x + (right ? m.w : -m.w), y: y + (top ? m.h : -m.h), right, top, placed: PLACED };\n}\n\n\
         function dropped() {\n\tlocalStorage.set(STORE, corner);\n}\n",
        concat!(include_str!("scripts/part_place.js"), include_str!("scripts/media_place.js")),
    ),
    (
        "\tconst stored = localStorage.get(STORE);\n\t// The place of the layer is the corner of the card\n\
         \tconst area = engine.canvasSize;\n\
         \tcorner = { x: value.x, y: value.y, right: value.x > area.x / 2, top: value.y > area.y / 2, placed: PLACED };\n\
         \tif (stored && isFinite(stored.x) && isFinite(stored.y) && (stored.placed || 0) === PLACED) corner = stored;\n",
        "",
    ),
    (OLD_CHANGE, "\tmoved(changed);\n"),
    ("\tconst m = middle();\n\treturn new Vec3(m.x, m.y, 0);\n", "\treturn middle();\n"),
];
/// Lets the user stop the heart from beating.
const BEAT_SWITCH: Edits = &[
    ("let size = 1, material;\n", "let size = 1, material;\n// The setting \"Audio responsive\"\nlet beats = true;\n"),
    (
        "\tif (changed.hasOwnProperty('heartsize')) ",
        "\tif (changed.hasOwnProperty('heartbeat')) beats = changed.heartbeat;\n\tif (changed.hasOwnProperty('heartsize')) ",
    ),
    ("\tconst hit = Math.min(1, ", "\tconst hit = !beats ? 0 : Math.min(1, "),
];
/// Lets the user choose between the colors of the song and one that stays.
const MEDIA_COLOR: Edits = &[
    (
        r#"let colors = { back: DARK, second: DARK }, now = { back: DARK, second: DARK };
"#,
        r#"let colors = { back: DARK, second: DARK }, now = { back: DARK, second: DARK, text: WHITE };
// "Color mode" setting: the colors of the cover, or always the same one
const FIXED = '2';
let mode = '1', chosen = DARK;
"#,
    ),
    (
        r#"/** Where everything goes, measured from the middle of the card, with the cover on the right. */
"#,
        r#"/** The colors that are shown now. */
function wanted() {
	if (mode !== FIXED) return { back: colors.back, second: colors.second, text: WHITE };
	// Without a card, the text gets the color
	if (style === MINIMAL) return { back: DARK, second: DARK, text: chosen };
	const light = chosen.x * 0.3 + chosen.y * 0.59 + chosen.z * 0.11;
	return { back: chosen, second: chosen, text: light > 0.6 ? DARK : WHITE };
}

/** Where everything goes, measured from the middle of the card, with the cover on the right. */
"#,
    ),
    (
        r#"	if (changed.hasOwnProperty('mediadisplaydirection')) direction = Number(changed.mediadisplaydirection) || 0;
"#,
        r#"	if (changed.hasOwnProperty('mediadisplaydirection')) direction = Number(changed.mediadisplaydirection) || 0;
	if (changed.hasOwnProperty('mediadisplaycolormode')) mode = String(changed.mediadisplaycolormode);
	if (changed.hasOwnProperty('mediadisplaycolor')) chosen = new Vec3(changed.mediadisplaycolor);
"#,
    ),
    (
        r#"	for (const key in colors) now[key] = now[key].mix(colors[key], 1 - Math.exp(-5 * Math.min(dt, 0.1)));
"#,
        r#"	const next = wanted();
	for (const key in now) now[key] = now[key].mix(next[key], 1 - Math.exp(-5 * Math.min(dt, 0.1)));
"#,
    ),
    (
        r#"opacity * textOpacity, WHITE);"#,
        r#"opacity * textOpacity, now.text);"#,
    ),
    (
        r#"opacity * textOpacity * 0.72, WHITE);"#,
        r#"opacity * textOpacity * 0.72, now.text);"#,
    ),
    (
        r#"	place(elapsed, -210, box.times || 0, 'left', times ? opacity * 0.6 : 0, WHITE);"#,
        r#"	place(elapsed, -210, box.times || 0, 'left', times ? opacity * 0.6 : 0, now.text);"#,
    ),
    (
        r#"	place(total, 210, box.times || 0, 'right', times ? opacity * 0.6 : 0, WHITE);"#,
        r#"	place(total, 210, box.times || 0, 'right', times ? opacity * 0.6 : 0, now.text);"#,
    ),
    (
        r#"	card.text = WHITE;
"#,
        r#"	card.text = now.text;
"#,
    ),
];
const OPACITY_UNIFORM: &str =
    "uniform float u_opacity; // {\"material\":\"opacity\",\"label\":\"Opacity\",\"default\":1,\"range\":[0,1]}\n";
/// Layer, its opacity, its shader below `wallpaper/` and the texts there the opacity goes to.
type Shader = (&'static str, &'static str, &'static str, [(&'static str, &'static str); 2]);
const SHADERS: [Shader; 2] = [
    ("Heart", "heartopacity", "shaders/effects/heart.frag", [
        ("\n// Two circles, and a straight side", "OPACITY\n// Two circles, and a straight side"),
        ("max(inside, glow));", "max(inside, glow) * u_opacity);"),
    ]),
    (BARS, "audiobaropacity", BARS_FILE, [
        ("\nvoid main() {\n", "OPACITY\nvoid main() {\n"),
        ("saturate(p.x / size.x)), a);", "saturate(p.x / size.x)), a * u_opacity);"),
    ]),
];

/// Until version 2.3.1 the layer of the audio bars had as many pixels as it shows on a 1080p screen, so they were
/// blurred on larger ones.
const BARS: &str = "Audio Bars";
const BARS_FILE: &str = "shaders/effects/audio_bars.frag";
const BARS_SIZE: [&str; 2] = ["440 1080", "880 3840"];
const BARS_SCRIPT: Edits = &[
    (
        "// Size of the layer: the longest bar, and the height it was made for\nconst REACH = 440, HEIGHT = 1080;\n",
        "// The longest bar, and the height it was made for\nconst REACH = 440, HEIGHT = 1080;\n// Pixels of the layer. More than it shows, so that the bars are sharp on 4K at every side\nconst LAYER = { x: 880, y: 3840 };\n",
    ),
    (
        "\tthisLayer.scale = new Vec3(side === LEFT ? -1 : 1, side === BOTTOM ? -stretch : stretch, 1);\n",
        "\tconst long = REACH / LAYER.x, wide = stretch * HEIGHT / LAYER.y;\n\tthisLayer.scale = new Vec3(side === LEFT ? -long : long, side === BOTTOM ? -wide : wide, 1);\n",
    ),
];
const BARS_SHADER: Edits = &[
    (
        "\t// Keeps the ends round in a stretched layer\n\tvec2 size = g_Texture0Resolution.xy * vec2(1.0, max(u_stretch, 0.1));\n",
        "\t// In pixels of the scene; the layer has more. Keeps the ends round in a stretched layer\n\tvec2 size = vec2(440.0, 1080.0 * max(u_stretch, 0.1));\n",
    ),
    (
        "\tfloat a = saturate(0.5 - d);\n",
        "\tfloat a = saturate(0.5 - d * g_Texture0Resolution.x / size.x);\n",
    ),
];

/// Until version 2.3.2 the parts only knew the scene. An ultrawide screen shows more at both sides, how much is
/// decided by `characters_position.js`; without it everything stays where it was.
const WIDE: [(&str, Edits); 5] = [
    ("Date/Time", WIDE_CLOCK),
    ("Media Display", WIDE_MEDIA),
    ("Heart", WIDE_HEART),
    (BARS, WIDE_BARS),
    ("Mouse Trail", WIDE_TRAIL),
];
const WIDE_CLOCK: Edits = &[
    (
        r#"/** So that something `half` * 2 large does not leave the screen. */
"#,
        r#"/** What the screen shows. An ultrawide one shows more at both sides, see the script of "Characters". */
function visible() {
	const scene = engine.canvasSize, x = shared.screenWidth || scene.x;
	return { x, y: scene.y, left: (scene.x - x) / 2 };
}

/** So that something `half` * 2 large does not leave the screen. */
"#,
    ),
    (
        r#"	const area = engine.canvasSize;
	return new Vec3(middleAt("#,
        r#"	const area = visible();
	return new Vec3(area.left + middleAt("#,
    ),
];
const WIDE_HEART: Edits = &[
    (
        r#"/** So that something `half` * 2 large does not leave the screen. */
"#,
        r#"/** What the screen shows. An ultrawide one shows more at both sides, see the script of "Characters". */
function visible() {
	const scene = engine.canvasSize, x = shared.screenWidth || scene.x;
	return { x, y: scene.y, left: (scene.x - x) / 2 };
}

/** So that something `half` * 2 large does not leave the screen. */
"#,
    ),
    (
        r#"	const area = engine.canvasSize, w = 78 * size,"#,
        r#"	const area = visible(), w = 78 * size,"#,
    ),
    (
        r#"	return new Vec3(onScreen(x,"#,
        r#"	return new Vec3(area.left + onScreen(x,"#,
    ),
    (
        r#"engine.screenResolution.x / engine.canvasSize.x;"#,
        r#"engine.screenResolution.x / visible().x;"#,
    ),
];
const WIDE_MEDIA: Edits = &[
    (
        r#"/** So that something `half` * 2 large does not leave the screen. */
"#,
        r#"/** What the screen shows. An ultrawide one shows more at both sides, see the script of "Characters". */
function visible() {
	const scene = engine.canvasSize, x = shared.screenWidth || scene.x;
	return { x, y: scene.y, left: (scene.x - x) / 2 };
}

/** So that something `half` * 2 large does not leave the screen. */
"#,
    ),
    (
        r#"	const s = SCALE * size, area = engine.canvasSize;
	return new Vec3(middleAt("#,
        r#"	const s = SCALE * size, area = visible();
	return new Vec3(area.left + middleAt("#,
    ),
];
const WIDE_BARS: Edits = &[
    (
        r#"	const screen = engine.canvasSize;
"#,
        r#"	// An ultrawide screen shows more at both sides, see the script of "Characters"
	const scene = engine.canvasSize;
	const screen = { x: shared.screenWidth || scene.x, y: scene.y };
	const left = (scene.x - screen.x) / 2;
"#,
    ),
    (
        r#"	value.x = side === RIGHT ? screen.x - REACH / 2 : side === LEFT ? REACH / 2 : screen.x / 2;
"#,
        r#"	value.x = left + (side === RIGHT ? screen.x - REACH / 2 : side === LEFT ? REACH / 2 : screen.x / 2);
"#,
    ),
];
const WIDE_TRAIL: Edits = &[
    (
        r#"	// Pixels of the scene, from the top like in the effect
	const now = new Vec2(cursor.x, 1080 - cursor.y);
"#,
        r#"	// An ultrawide screen shows more at both sides, see the script of "Characters". The layer covers all of it
	const wide = (shared.screenWidth || 1920) / 1920;
	thisLayer.scale = new Vec3(wide, wide, 1);
	// Pixels of the layer, from the top like in the effect
	const now = new Vec2(960 + (cursor.x - 960) / wide, 540 - (cursor.y - 540) / wide);
"#,
    ),
    (
        r#"	draw.radius = show.radius = 30 * size;
"#,
        r#"	draw.radius = show.radius = 30 * size / wide;
"#,
    ),
];

/// All or nothing: a text that someone changed by hand stays as it is.
fn edited(text: &str, edits: &[(&str, &str)]) -> Option<String> {
    let mut text = text.replace("\r\n", "\n");
    for (old, new) in edits {
        if text.matches(old).count() != 1 {
            return None;
        }
        text = text.replace(old, new);
    }
    Some(text)
}

/// Setting of a part, as it is in project.json.
#[derive(Debug, Serialize)]
pub struct Setting {
    #[serde(rename = "type")]
    kind: String,
    /// A color is [red, green, blue], 0 to 255.
    value: Value,
    min: Option<f64>,
    max: Option<f64>,
    step: Option<f64>,
    /// The values of a list.
    options: Vec<Value>,
}

/// What this wallpaper has, by name.
#[derive(Debug, Default, Serialize)]
pub struct Display {
    pub settings: BTreeMap<&'static str, Setting>,
    /// "clock", "media" and "heart" if they can be moved: "Position X" and "Position Y", from 0 to 100. There the
    /// part touches the edges of the screen, 0 is on the left and at the bottom.
    pub places: BTreeMap<&'static str, [f64; 2]>,
}

/// Only what was changed.
#[derive(Debug, Default, Deserialize)]
pub struct Changes {
    #[serde(default)]
    pub settings: Map<String, Value>,
    #[serde(default)]
    pub places: BTreeMap<String, [f64; 2]>,
}

fn color(text: &str) -> Option<[u8; 3]> {
    let parts: Vec<u8> =
        text.split_whitespace().filter_map(|n| Some((n.parse::<f64>().ok()? * 255.0).round() as u8)).collect();
    parts.try_into().ok()
}

impl Setting {
    fn read(p: &Value) -> Option<Self> {
        let kind = p["type"].as_str()?.to_owned();
        let value = if kind == "color" { json!(color(p["value"].as_str()?)?) } else { p["value"].clone() };
        let options = p["options"].as_array().into_iter().flatten().map(|o| o["value"].clone()).collect();
        Some(Self { kind, value, min: p["min"].as_f64(), max: p["max"].as_f64(), step: p["step"].as_f64(), options })
    }
}

/// The value as Wallpaper Engine writes it in project.json and in scene.json, `None` if it does not fit.
fn value_for(p: &Value, new: &Value) -> Option<(Value, Value)> {
    let same = |v: Value| Some((v.clone(), v));
    match p["type"].as_str()? {
        "bool" => same(new.as_bool()?.into()),
        "slider" => {
            let n = new.as_f64()?.clamp(p["min"].as_f64()?, p["max"].as_f64()?);
            // Without errors like 0.30000000000000004
            let n = (n * 1000.0).round() / 1000.0;
            same(if n.fract() == 0.0 { json!(n as i64) } else { json!(n) })
        }
        "combo" => p["options"].as_array()?.iter().any(|o| o["value"] == *new).then(|| new.clone()).and_then(same),
        "color" => {
            let [r, g, b] = serde_json::from_value::<[u8; 3]>(new.clone()).ok()?.map(|n| f64::from(n) / 255.0);
            Some((format!("{r} {g} {b}").into(), format!("{r:.5} {g:.5} {b:.5}").into()))
        }
        _ => None,
    }
}

/// Everything in the scene that follows this setting also has its value.
fn follow(scene: &mut Value, setting: &str, value: &Value) {
    match scene {
        Value::Array(all) => all.iter_mut().for_each(|v| follow(v, setting, value)),
        Value::Object(all) => {
            if all.get("user").is_some_and(|u| u == setting) && all.contains_key("value") {
                all["value"] = value.clone();
            }
            all.values_mut().for_each(|v| follow(v, setting, value));
        }
        _ => {}
    }
}

/// Moving parts in front of the character or behind it, also while no picture is loaded.
const ORDER: [&str; 2] = [
    "\tconst pictures = thisScene.getLayer('Characters').getChildren().filter((l) => l.name !== 'Cigarette Smoke');\n\
     \tif (!pictures.length) return;\n",
    "\t// The pictures are loaded right in front of the group they belong to\n\
     \tconst group = thisScene.getLayer('Characters');\n\
     \tconst pictures = [group].concat(group.getChildren().filter((l) => l.name !== 'Cigarette Smoke'));\n",
];

fn place_names(part: &str) -> [String; 2] {
    [format!("{part}posx"), format!("{part}posy")]
}

/// As the slider in Wallpaper Engine shows it.
fn place_value(part: f64) -> Value {
    let n = (part.clamp(0.0, 100.0) * 20.0).round() / 20.0;
    if n.fract() == 0.0 { json!(n as i64) } else { json!(n) }
}

/// The settings for a place of version 2.1.1 or older: the middle of a part, or the corner of the media display that
/// is nearest to the edge of the screen. The song is a short one.
fn place_of(name: &str, part: &str, properties: &Map<String, Value>, [x, y]: [f64; 2]) -> [Value; 2] {
    let size = properties.get(&format!("{part}size")).and_then(|p| p["value"].as_f64()).unwrap_or(1.0);
    let style = properties.get(&format!("{part}style")).and_then(|p| p["value"].as_str()).unwrap_or("1");
    let [w, h] = match (name, style) {
        ("heart", _) => [78.0, 67.0],
        ("clock", "2") => [100.0, 65.0],
        ("clock", "3") => [120.0, 65.0],
        ("clock", _) => [130.0, 65.0],
        (_, "2") => [75.0, 40.0],
        (_, "3") => [117.0, 158.5],
        _ => [123.0, 45.0],
    }
    .map(|n| n * size);
    let corner = |at: f64, half: f64, end: f64| if name != "media" { at } else if at > end / 2.0 { at - half } else { at + half };
    let value = |at: f64, half: f64, end: f64| {
        let free = end - 2.0 * half;
        place_value(if free <= 0.0 { 50.0 } else { (corner(at, half, end) - half) / free * 100.0 })
    };
    [value(x, w, 1920.0), value(y, h, 1080.0)]
}

/// Also in conditions and in scripts that were changed by hand.
fn replace_everywhere(all: &mut Value, old: &str, new: &str) {
    match all {
        Value::String(text) if text.contains(old) => *text = text.replace(old, new),
        Value::Array(all) => all.iter_mut().for_each(|v| replace_everywhere(v, old, new)),
        Value::Object(all) => all.values_mut().for_each(|v| replace_everywhere(v, old, new)),
        _ => {}
    }
}

impl Wallpaper {
    /// The heart of a wallpaper from version 2.4.0 or older gets its new name, at the same place and with its value.
    pub(crate) fn rename_heart(&mut self) {
        let [old, old_text] = OLD_HEART;
        let Some(properties) = self.project["general"]["properties"].as_object_mut() else { return };
        if !properties.contains_key(old) || properties.contains_key(HEART_SWITCH) {
            return;
        }
        *properties = std::mem::take(properties)
            .into_iter()
            .map(|(name, p)| (if name == old { HEART_SWITCH.to_owned() } else { name }, p))
            .collect();
        for p in properties.values_mut() {
            if p["type"] == "group" && p["text"] == old_text {
                p["text"] = "Heart".into();
            }
            replace_everywhere(p, old, HEART_SWITCH);
        }
        replace_everywhere(&mut self.scene, old, HEART_SWITCH);
    }

    pub(crate) fn renew_order(&mut self) {
        for layer in self.objects_mut() {
            let Some(script) = layer["origin"]["script"].as_str().filter(|s| s.contains(ORDER[0])) else { continue };
            layer["origin"]["script"] = script.replace(ORDER[0], ORDER[1]).into();
        }
    }

    fn part(&mut self, layer: &str) -> Option<&mut Value> {
        self.objects_mut().iter_mut().find(|o| o["name"] == layer)
    }

    /// Lets the scripts know places from this program and opacity. Returns the opacities that work.
    fn renew(&mut self) -> Vec<&'static str> {
        let mut opacities = Vec::new();
        for ((name, layer, part), edits) in MOVABLE.into_iter().zip([CLOCK, MEDIA, HEART]) {
            let Some(origin) = self.part(layer).map(|l| &mut l["origin"]) else { continue };
            let Some(script) = origin["script"].as_str() else { continue };
            if !script.contains(PLACED) && !script.contains(&place_names(part)[0]) {
                let Some(new) = edited(script, edits) else { continue };
                origin["script"] = new.into();
                if name == "media" {
                    origin["value"] = FIRST_CORNER.into();
                }
            }
            if name == "media" && let Some(new) = origin["script"].as_str().and_then(|script| edited(script, MEDIA_COLOR)) {
                origin["script"] = new.into();
            }
            if name != "heart" {
                opacities.extend(OPACITIES.map(|(opacity, ..)| opacity).into_iter().find(|o| o.starts_with(part))); // the shader of the heart does it
            }
        }
        opacities
    }

    /// "Position X" and "Position Y" with the place the part had until now, instead of "Lock position".
    fn place_settings(&mut self) {
        for ((name, layer, part), edits) in MOVABLE.into_iter().zip([CLOCK_PLACE, MEDIA_PLACE, HEART_PLACE]) {
            let names = place_names(part);
            let Some(origin) = self.part(layer).map(|l| l["origin"].clone()) else { continue };
            let Some((before, rest)) = origin["script"].as_str().and_then(|s| s.split_once(PLACED)) else { continue };
            let Some((_, after)) = rest.split_once(";\n") else { continue };
            let Some(script) = edited(&format!("{before}{after}"), edits) else { continue };
            let at: Vec<f64> =
                origin["value"].as_str().unwrap_or("").split_whitespace().filter_map(|n| n.parse().ok()).collect();
            let [x, y, ..] = at[..] else { continue };
            let Some(properties) = self.project["general"]["properties"].as_object_mut() else { return };
            let Some(lock) = properties.shift_remove(&format!("lock{part}")) else { continue };
            let (first, condition) = (order(&lock), lock["condition"].clone());
            let values = place_of(name, part, properties, [x, y]);
            for (((name, value), text), at) in names.into_iter().zip(values).zip(["Position X", "Position Y"]).zip(first..) {
                if at > first {
                    make_room(properties, at);
                }
                properties.insert(name, json!({
                    "condition": condition, "fraction": true, "index": 0, "max": 100, "min": 0, "order": at,
                    "precision": 2, "step": 0.05, "text": text, "type": "slider", "value": value,
                }));
            }
            self.part(layer).unwrap()["origin"]["script"] = script.replace("@part", part).into();
        }
    }

    fn opacity_settings(&mut self, opacities: &[&str]) {
        let Some(properties) = self.project["general"]["properties"].as_object_mut() else { return };
        for (name, after, switch) in OPACITIES {
            if !opacities.contains(&name) || properties.contains_key(name) {
                continue;
            }
            let Some(at) = properties.get(after).map(|p| order(p) + 1) else { continue };
            make_room(properties, at);
            properties.insert(name.to_owned(), json!({
                "condition": format!("{switch}.value"), "fraction": true, "index": 0, "max": 1, "min": 0.1, "order": at,
                "precision": 2, "step": 0.05, "text": "Opacity", "type": "slider", "value": 1,
            }));
        }
    }

    /// "Audio responsive" of the heart, if its script knows about it.
    fn beat_setting(&mut self) {
        let Some(script) = self.part("Heart").map(|l| &mut l["origin"]["script"]) else { return };
        let Some(text) = script.as_str() else { return };
        if !text.contains(HEART_BEAT) {
            let Some(new) = edited(text, BEAT_SWITCH) else { return };
            *script = new.into();
        }
        let Some(properties) = self.project["general"]["properties"].as_object_mut() else { return };
        let Some(place) = properties.get("heartposy") else { return };
        let (at, condition) = (order(place) + 1, place["condition"].clone());
        if properties.contains_key(HEART_BEAT) {
            return;
        }
        make_room(properties, at);
        properties.insert(HEART_BEAT.into(), json!({
            "condition": condition, "index": 0, "order": at, "text": "Audio responsive", "type": "bool", "value": true,
        }));
    }

    /// Gives the layer of the audio bars enough pixels for a 4K screen. Returns its new shader. Only all of it
    /// together: the script, the shader and the size of the layer have to fit.
    fn sharp_bars(&mut self, shader: &str) -> Option<String> {
        let numbers = |text: &str| text.split_whitespace().filter_map(|n| n.parse().ok()).collect::<Vec<f64>>();
        let layer = self.part(BARS)?;
        if numbers(layer["size"].as_str()?) != numbers(BARS_SIZE[0]) {
            return None;
        }
        let script = edited(layer["origin"]["script"].as_str()?, BARS_SCRIPT)?;
        let shader = edited(shader, BARS_SHADER)?;
        layer["origin"]["script"] = script.into();
        layer["size"] = BARS_SIZE[1].into();
        // The script sets it as well, this is what the editor shows
        layer["scale"] = "0.5 0.28125 1".into();
        Some(shader)
    }

    /// Lets the parts use the whole width of an ultrawide screen.
    fn wide_places(&mut self) {
        for (layer, edits) in WIDE {
            let Some(origin) = self.part(layer).map(|l| &mut l["origin"]) else { continue };
            if let Some(new) = origin["script"].as_str().and_then(|script| edited(script, edits)) {
                origin["script"] = new.into();
            }
        }
    }

    /// How the media display gets its color, if its script knows about it.
    fn media_color_settings(&mut self) {
        let knows = |l: &mut Value| l["origin"]["script"].as_str().is_some_and(|s| s.contains(MEDIA_COLOR_MODE));
        if !self.part("Media Display").is_some_and(knows) {
            return;
        }
        let Some(properties) = self.project["general"]["properties"].as_object_mut() else { return };
        if properties.contains_key(MEDIA_COLOR_MODE) {
            return;
        }
        let Some(at) = properties.get("mediadisplayopacity").map(|p| order(p) + 1) else { return };
        let all = [
            (MEDIA_COLOR_MODE, json!({
                "condition": "mediadisplay.value", "index": 0,
                "options": [{ "label": "From the song", "value": "1" }, { "label": "Fixed color", "value": "2" }],
                "text": "Color mode", "type": "combo", "value": "1",
            })),
            ("mediadisplaycolor", json!({
                "condition": format!("mediadisplay.value && {MEDIA_COLOR_MODE}.value == '2'"), "index": 0,
                "text": "Color", "type": "color", "value": "0.42745 0 0.27059",
            })),
        ];
        for (order, (name, mut setting)) in (at..).zip(all) {
            make_room(properties, order);
            setting["order"] = order.into();
            properties.insert(name.to_owned(), setting);
        }
    }

    /// The category "Background" above the one of the characters, only once: what was moved in the editor
    /// afterwards stays there. A category reaches to the next one, so the characters need one too.
    pub(crate) fn background_category(&mut self) {
        let Some(properties) = self.project["general"]["properties"].as_object_mut() else { return };
        let Some(characters) = properties.get(REMOVE).map(order) else { return };
        if properties.contains_key(BACKGROUND) || !properties.contains_key("backgroundcolor") {
            return;
        }
        let group = |text: &str, order: i64| json!({
            "index": 0, "open": true, "order": order, "text": text, "type": "group", "value": "",
        });
        if !properties.values().any(|p| p["type"] == "group" && order(p) <= characters) {
            make_room(properties, characters);
            properties.insert("groupcharacter".into(), group("Character", characters));
        }
        let moved: Vec<_> =
            ["backgroundcolor", "schemecolor"].into_iter().filter_map(|name| Some((name, properties.shift_remove(name)?))).collect();
        let at = properties.values().filter(|p| p["type"] == "group").map(order).min().unwrap_or(characters);
        for _ in 0..=moved.len() {
            make_room(properties, at);
        }
        properties.insert(BACKGROUND.into(), group("Background", at));
        for (order, (name, mut setting)) in (at + 1..).zip(moved) {
            setting["order"] = order.into();
            properties.insert(name.into(), setting);
        }
    }

    /// The category "Mouse Reaction", off at first. It comes after everything that belongs to the characters.
    fn reaction_settings(&mut self) {
        if self.group_mut().is_none() {
            return;
        }
        let Some(properties) = self.project["general"]["properties"].as_object_mut() else { return };
        if properties.contains_key("mousereaction") {
            return;
        }
        let categories = ["groupcharactermotion", WHO];
        let Some(before) = categories.iter().find_map(|name| properties.get(*name)).map(order) else { return };
        let next = properties.values().filter(|p| p["type"] == "group").map(order).filter(|n| *n > before).min();
        let at = next.unwrap_or_else(|| properties.values().map(order).max().unwrap_or(before) + 1);
        let slider = |text: &str, min: f64| json!({
            "condition": "mousereaction.value", "fraction": true, "index": 0, "max": 3, "min": min, "precision": 2,
            "step": 0.05, "text": text, "type": "slider", "value": 1,
        });
        let all = [
            ("groupmousereaction", json!({ "index": 0, "open": false, "text": "Mouse Reaction", "type": "group", "value": "" })),
            ("mousereaction", json!({ "index": 0, "text": "Character reacts to the mouse", "type": "bool", "value": false })),
            ("mousereactionstrength", slider("Strength", 0.1)),
            ("mousereactionspeed", slider("Speed", 0.3)),
        ];
        for (order, (name, mut setting)) in (at..).zip(all) {
            make_room(properties, order);
            setting["order"] = order.into();
            properties.insert(name.to_owned(), setting);
        }
    }

    fn read_display(&self) -> Display {
        let properties = &self.project["general"]["properties"];
        let settings = SETTINGS.into_iter().filter_map(|name| Some((name, Setting::read(&properties[name])?))).collect();
        let mut places = BTreeMap::new();
        for (name, _, part) in MOVABLE {
            if let [Some(x), Some(y)] = place_names(part).map(|n| properties[&n]["value"].as_f64()) {
                places.insert(name, [x, y]);
            }
        }
        Display { settings, places }
    }

    fn change_display(&mut self, changes: &Changes) {
        for (name, new) in &changes.settings {
            if !SETTINGS.contains(&name.as_str()) {
                continue;
            }
            let setting = &mut self.project["general"]["properties"][name.as_str()];
            let Some((value, in_scene)) = value_for(setting, new) else { continue };
            setting["value"] = value;
            follow(&mut self.scene, name, &in_scene);
        }
        for (name, _, part) in MOVABLE {
            let Some(place) = changes.places.get(name) else { continue };
            for (setting, value) in place_names(part).into_iter().zip(place) {
                let setting = &mut self.project["general"]["properties"][setting];
                if setting.is_object() {
                    setting["value"] = place_value(*value);
                }
            }
        }
    }
}

impl Project {
    /// An older wallpaper is shown as it will be after the first change.
    pub fn display(&self) -> Result<Display> {
        Ok(self.renewed_display()?.0.read_display())
    }

    pub fn save_display(&self, changes: &Changes) -> Result<()> {
        let (mut w, shaders) = self.renewed_display()?;
        w.change_display(changes);
        // They also work with the old scene, in case that cannot be written
        for (file, text) in shaders {
            let path = self.wallpaper().join(file);
            fs::write(&path, text).at(&path)?;
        }
        self.save(&mut w)
    }

    /// The wallpaper and the shaders that have to be written with it.
    fn renewed_display(&self) -> Result<(Wallpaper, Vec<(&'static str, String)>)> {
        let mut w = self.load()?;
        let mut opacities = w.renew();
        let mut files = Vec::new();
        for (layer, opacity, file, edits) in SHADERS {
            let Ok(text) = fs::read_to_string(self.wallpaper().join(file)) else { continue };
            if !text.contains("u_opacity") {
                let edits = edits.map(|(old, new)| (old, new.replace("OPACITY", OPACITY_UNIFORM)));
                let Some(text) = edited(&text, &edits.each_ref().map(|(old, new)| (*old, new.as_str()))) else { continue };
                files.push((file, text));
            }
            let Some(layer) = w.part(layer) else { continue };
            let Some(values) = layer["effects"][0]["passes"][0]["constantshadervalues"].as_object_mut() else { continue };
            values.entry("opacity").or_insert_with(|| json!({ "user": opacity, "value": 1 }));
            opacities.push(opacity);
        }
        let changed = files.iter().position(|(file, _)| *file == BARS_FILE);
        let shader = match changed {
            Some(at) => Some(files[at].1.clone()),
            None => fs::read_to_string(self.wallpaper().join(BARS_FILE)).ok(),
        };
        if let Some(new) = shader.and_then(|text| w.sharp_bars(&text)) {
            match changed {
                Some(at) => files[at].1 = new,
                None => files.push((BARS_FILE, new)),
            }
        }
        w.opacity_settings(&opacities);
        w.place_settings();
        w.wide_places();
        w.beat_setting();
        w.media_color_settings();
        w.reaction_settings();
        Ok((w, files))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::read;
    use crate::templates::Start;

    fn swapped(edits: &[(&'static str, &'static str)]) -> Vec<(&'static str, &'static str)> {
        edits.iter().rev().map(|(old, new)| (*new, *old)).collect()
    }

    /// The parts as version 2.1.1 wrote them, without the settings for their place.
    fn without_places(w: &mut Wallpaper) {
        let old: Value = serde_json::from_str(include_str!("tests/parts-2.1.1.json")).unwrap();
        for (_, layer, _) in MOVABLE {
            let origin = &mut w.part(layer).unwrap()["origin"];
            for key in ["script", "value"] {
                origin[key] = old[layer][key].clone();
            }
        }
        let properties = w.project["general"]["properties"].as_object_mut().unwrap();
        for name in MOVABLE.iter().flat_map(|(_, _, part)| place_names(part)).chain([HEART_BEAT.to_owned()]) {
            let at = order(&properties.shift_remove(&name).unwrap());
            for p in properties.values_mut().filter(|p| order(p) > at) {
                p["order"] = (order(p) - 1).into();
            }
        }
        for (_, _, part) in MOVABLE {
            let layer = &properties[&format!("{part}layer")];
            let (at, condition) = (order(layer) + 1, layer["condition"].clone());
            make_room(properties, at);
            let lock = json!({ "condition": condition, "index": 0, "order": at, "text": "Lock position", "type": "bool", "value": true });
            properties.insert(format!("lock{part}"), lock);
        }
    }

    /// The audio bars as version 2.3.1 wrote them.
    fn blurred_bars(p: &Project, w: &mut Wallpaper) {
        let layer = w.part(BARS).unwrap();
        layer["origin"]["script"] = edited(layer["origin"]["script"].as_str().unwrap(), &swapped(BARS_SCRIPT)).unwrap().into();
        layer["size"] = "440.00000 1080.00000".into();
        layer["scale"] = "1 1 1".into();
        let path = p.wallpaper().join(BARS_FILE);
        fs::write(&path, edited(&fs::read_to_string(&path).unwrap(), &swapped(BARS_SHADER)).unwrap()).unwrap();
    }

    /// Character Stage as it was before this page.
    fn first_version(root: &std::path::Path) -> Project {
        Project::create(root, "One", Start::CharacterStage, None).unwrap();
        let p = Project::open(root).unwrap();
        let mut w = p.load().unwrap();
        without_places(&mut w);
        for ((_, layer, _), edits) in MOVABLE.into_iter().zip([CLOCK, MEDIA, HEART]) {
            let origin = &mut w.part(layer).unwrap()["origin"];
            let mut old = origin["script"].as_str().unwrap().to_owned();
            if layer == "Media Display" {
                old = edited(&old, &swapped(MEDIA_COLOR)).unwrap();
            }
            let old = edited(&old, &swapped(edits)).unwrap();
            origin["script"] = old.into();
            if layer == "Media Display" {
                origin["value"] = "326 120 0".into();
            }
        }
        blurred_bars(&p, &mut w);
        for (layer, _, file, edits) in SHADERS {
            let path = p.wallpaper().join(file);
            let text = fs::read_to_string(&path).unwrap().replace("\r\n", "\n").replace(OPACITY_UNIFORM, "OPACITY");
            fs::write(&path, edited(&text, &swapped(&edits)).unwrap()).unwrap();
            let values = &mut w.part(layer).unwrap()["effects"][0]["passes"][0]["constantshadervalues"];
            values.as_object_mut().unwrap().shift_remove("opacity");
        }
        w.project["general"]["properties"].as_object_mut().unwrap().retain(|name, _| !name.ends_with("opacity") && !name.contains("mousereaction") && !name.starts_with("mediadisplaycolor"));
        p.save(&mut w).unwrap();
        p
    }

    #[test]
    fn a_wallpaper_of_the_first_versions_is_brought_up_to_date() {
        let top = tempfile::tempdir().unwrap();
        let p = first_version(&top.path().join("one"));
        let before = fs::read(p.wallpaper().join("scene.json")).unwrap();
        let shown = p.display().unwrap();
        assert_eq!(shown.settings.len(), SETTINGS.len());
        assert_eq!(shown.places["media"], [3.8, 7.6]);
        assert_eq!(shown.places["clock"], [15.7, 66.85]);
        assert_eq!(fs::read(p.wallpaper().join("scene.json")).unwrap(), before, "looking changes nothing");

        p.save_display(&Changes::default()).unwrap();
        // Now it is like a new one
        let fresh = top.path().join("fresh");
        Project::create(&fresh, "One", Start::CharacterStage, None).unwrap();
        let fresh = Project::open(&fresh).unwrap();
        let mut both = [p.load().unwrap(), fresh.load().unwrap()];
        for (_, layer, _) in MOVABLE {
            let [a, b] = both.each_mut().map(|w| w.part(layer).unwrap().clone());
            assert_eq!(a["origin"]["script"], b["origin"]["script"], "{layer}");
            assert_eq!(a["effects"], b["effects"], "{layer}");
        }
        for (_, _, file, _) in SHADERS {
            let [a, b] = [&p, &fresh].map(|p| fs::read_to_string(p.wallpaper().join(file)).unwrap().replace("\r\n", "\n"));
            assert_eq!(a, b);
        }
        // The new category is above the one of the clock
        let properties = &both[0].project["general"]["properties"];
        assert_eq!(order(&properties["mousereactionspeed"]) + 1, order(&properties["groupdatetime"]));
        assert_eq!((&properties["mousereaction"]["value"], &properties["mousereactionstrength"]["value"]), (&json!(false), &json!(1)));
        for (name, after, _) in OPACITIES {
            let [mut old, new] = both.each_ref().map(|w| w.project["general"]["properties"].clone());
            assert_eq!(order(&old[name]), order(&old[after]) + 1);
            old[name]["order"] = new[name]["order"].clone();
            assert_eq!(old[name], new[name]);
        }
        for name in [MEDIA_COLOR_MODE, "mediadisplaycolor"] {
            let [mut old, new] = both.each_ref().map(|w| w.project["general"]["properties"].clone());
            assert_eq!(order(&old["mediadisplaycolor"]), order(&old["mediadisplayopacity"]) + 2);
            old[name]["order"] = new[name]["order"].clone();
            assert_eq!(old[name], new[name]);
        }
    }

    #[test]
    fn the_heart_of_an_older_wallpaper_gets_its_new_name() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::CharacterStage, None).unwrap();
        let p = Project::open(&root).unwrap();
        p.save_display(&Changes { settings: json!({ "heart": true }).as_object().unwrap().clone(), ..Default::default() }).unwrap();
        let new = p.load().unwrap();
        assert_eq!(new.project["general"]["properties"]["groupheart"]["text"], "Heart");

        // As version 2.4.0 wrote it
        let files = ["project.json", "scene.json"].map(|file| p.wallpaper().join(file));
        let [name, text] = OLD_HEART;
        for path in &files {
            let old = fs::read_to_string(path).unwrap();
            let old = old
                .replace("\"heart\" : {", &format!("\"{name}\" : {{"))
                .replace("heart.value", &format!("{name}.value"))
                .replace("\"user\" : \"heart\"", &format!("\"user\" : \"{name}\""))
                .replace("\"text\" : \"Heart\"", &format!("\"text\" : \"{text}\""));
            assert!(old.contains(name));
            fs::write(path, old).unwrap();
        }
        let before = files.each_ref().map(|path| fs::read(path).unwrap());
        assert_eq!(p.display().unwrap().settings["heart"].value, json!(true));
        assert_eq!(files.each_ref().map(|path| fs::read(path).unwrap()), before, "looking changes nothing");

        p.save_display(&Changes::default()).unwrap();
        for path in &files {
            let now = fs::read_to_string(path).unwrap();
            assert!(!now.contains(name) && !now.contains(text));
        }
        let now = p.load().unwrap();
        assert_eq!((&now.scene, &now.project), (&new.scene, &new.project));
        let names = |w: &Wallpaper| w.project["general"]["properties"].as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        assert_eq!(names(&now), names(&new));

        // A setting of the user with the new name stays
        let mut own = now;
        own.project["general"]["properties"][name] = json!({ "text": "Mine", "type": "bool", "value": true });
        let same = own.project.clone();
        own.rename_heart();
        assert_eq!(own.project, same);
    }

    #[test]
    fn audio_bars_get_enough_pixels_for_4k_once() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::CharacterStage, None).unwrap();
        let p = Project::open(&root).unwrap();
        let shader = |p: &Project| fs::read_to_string(p.wallpaper().join(BARS_FILE)).unwrap().replace("\r\n", "\n");
        let (new, sharp) = (p.load().unwrap().part(BARS).unwrap().clone(), shader(&p));
        let mut w = p.load().unwrap();
        blurred_bars(&p, &mut w);
        p.save(&mut w).unwrap();
        for _ in 0..2 {
            p.save_display(&Changes::default()).unwrap();
            assert_eq!(p.load().unwrap().part(BARS).unwrap().clone(), new);
            assert_eq!(shader(&p), sharp);
        }
        // With a shader that was changed by hand everything stays: it would not fit the larger layer
        let mut w = p.load().unwrap();
        blurred_bars(&p, &mut w);
        p.save(&mut w).unwrap();
        fs::write(p.wallpaper().join(BARS_FILE), "// mine u_opacity").unwrap();
        p.save_display(&Changes::default()).unwrap();
        assert_eq!(p.load().unwrap().part(BARS).unwrap()["size"], "440.00000 1080.00000");
        assert_eq!(shader(&p), "// mine u_opacity");
    }

    #[test]
    fn parts_use_the_whole_width_of_an_ultrawide_screen() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::CharacterStage, None).unwrap();
        let p = Project::open(&root).unwrap();
        let new = p.load().unwrap().scene;
        // As version 2.3.2 wrote it
        let mut w = p.load().unwrap();
        for (layer, edits) in WIDE {
            let origin = &mut w.part(layer).unwrap()["origin"];
            let old = edited(origin["script"].as_str().unwrap(), &swapped(edits)).unwrap();
            assert!(!old.contains("screenWidth"));
            origin["script"] = old.into();
        }
        p.save(&mut w).unwrap();
        for _ in 0..2 {
            p.save_display(&Changes::default()).unwrap();
            assert_eq!(p.load().unwrap().scene, new);
        }
        let mut w = p.load().unwrap();
        w.part("Heart").unwrap()["origin"]["script"] = "// mine\nconst area = engine.canvasSize;".into();
        p.save(&mut w).unwrap();
        p.save_display(&Changes::default()).unwrap();
        assert_eq!(p.load().unwrap().part("Heart").unwrap()["origin"]["script"], "// mine\nconst area = engine.canvasSize;");
    }

    #[test]
    fn the_background_comes_first_and_only_once() {
        let arrange = |settings: Value| {
            let mut w = Wallpaper { scene: json!({}), project: json!({ "general": { "properties": settings } }) };
            w.background_category();
            let all = w.project["general"]["properties"].as_object().unwrap().clone();
            let mut names: Vec<_> = all.iter().map(|(name, p)| (order(p), name.clone())).collect();
            names.sort();
            (names.into_iter().map(|(_, name)| name).collect::<Vec<_>>().join(" "), Value::from(all))
        };
        let group = |order: i64| json!({ "order": order, "type": "group" });
        let old = json!({
            "own": { "order": 1 }, "groupcharacter": group(2), REMOVE: { "order": 3 }, WHO: { "order": 4 },
            "backgroundcolor": { "order": 5, "value": "1 0 0" }, "schemecolor": { "order": 6 }, "groupdatetime": group(7),
        });
        let (names, new) = arrange(old);
        assert_eq!(names, format!("own {BACKGROUND} backgroundcolor schemecolor groupcharacter {REMOVE} {WHO} groupdatetime"));
        assert_eq!(new["backgroundcolor"]["value"], "1 0 0");
        // Moved in the editor
        let mut moved = new.clone();
        moved["backgroundcolor"]["order"] = 99.into();
        assert_eq!(arrange(moved.clone()).1, moved);
        // Without any character there is nothing to arrange
        let alone = json!({ "backgroundcolor": { "order": 5 } });
        assert_eq!(arrange(alone.clone()).1, alone);
    }

    #[test]
    fn a_wallpaper_from_before_there_was_a_color_mode_gets_it_once() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::CharacterStage, None).unwrap();
        let p = Project::open(&root).unwrap();
        let new = p.load().unwrap();
        let mut w = p.load().unwrap();
        without_places(&mut w);
        let origin = &mut w.part("Media Display").unwrap()["origin"];
        let old = edited(origin["script"].as_str().unwrap(), &swapped(MEDIA_COLOR)).unwrap();
        assert!(old.contains(PLACED) && !old.contains("mediadisplaycolor"));
        origin["script"] = old.into();
        w.project["general"]["properties"].as_object_mut().unwrap().retain(|name, _| !name.starts_with("mediadisplaycolor"));
        p.save(&mut w).unwrap();
        for _ in 0..2 {
            p.save_display(&Changes::default()).unwrap();
            let now = p.load().unwrap();
            assert_eq!(without_values(&now), without_values(&new));
            let sorted = |w: &Wallpaper| {
                let all = w.project["general"]["properties"].as_object().unwrap();
                let mut all: Vec<_> = all.iter().map(|(name, p)| (order(p), name.clone(), p["value"].clone())).collect();
                all.sort_by_key(|(n, name, _)| (*n, name.clone()));
                all.into_iter().map(|(_, name, value)| (name, value)).collect::<Vec<_>>()
            };
            assert_eq!(sorted(&now), sorted(&new));
        }
        // Changed by hand: it stays, and gets no settings that do nothing
        let mut w = p.load().unwrap();
        w.part("Media Display").unwrap()["origin"]["script"] = "const PLACED = 0;".into();
        w.project["general"]["properties"].as_object_mut().unwrap().retain(|name, _| !name.starts_with("mediadisplaycolor"));
        p.save(&mut w).unwrap();
        assert!(!p.display().unwrap().settings.contains_key(MEDIA_COLOR_MODE));
    }

    #[test]
    fn values_and_places_are_the_new_normal_ones() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::CharacterStage, None).unwrap();
        let p = Project::open(&root).unwrap();
        let change = |settings: Value, places: Value| {
            p.save_display(&serde_json::from_value(json!({ "settings": settings, "places": places })).unwrap()).unwrap();
        };
        change(
            json!({
                "heartcolor": [255, 0, 51], "heartsize": 99, "heartbeat": false, "heartopacity": 0.45, "datetimestyle": "3", "audiobars": false,
                "audiobarside": "9", "character": "x", "backgroundcolor": [0, 51, 102],
            }),
            json!({ "heart": [12.34, -20], "media": [100, 90], "nothing": [1, 2] }),
        );
        let shown = p.display().unwrap();
        let value = |name: &str| shown.settings[name].value.clone();
        assert_eq!(value("heartcolor"), json!([255, 0, 51]));
        assert_eq!((value("heartsize"), value("heartopacity")), (json!(8), json!(0.45)));
        assert_eq!((value("datetimestyle"), value("audiobars")), (json!("3"), json!(false)));
        assert_eq!(value(HEART_BEAT), json!(false));
        assert_eq!(value("audiobarside"), json!("0"), "not one of the list");
        assert_eq!(p.background(), [0, 51, 102]);
        assert_eq!((shown.places["heart"], shown.places["media"]), ([12.35, 0.0], [100.0, 90.0]));
        assert_eq!(shown.places["clock"], [15.7, 66.85]);

        let scene = read(&p.wallpaper().join("scene.json")).unwrap();
        let layer = |name: &str| scene["objects"].as_array().unwrap().iter().find(|o| o["name"] == name).unwrap();
        let values = &layer("Heart")["effects"][0]["passes"][0]["constantshadervalues"];
        assert_eq!(values["color"]["value"], "1.00000 0.00000 0.20000");
        assert_eq!(values["opacity"], json!({ "user": "heartopacity", "value": 0.45 }));
        assert_eq!(layer("Audio Bars")["visible"]["value"], false);
        // Wallpaper Engine shows the same numbers, whole ones without a point
        let project = p.load().unwrap().project;
        let set = |name: &str| project["general"]["properties"][name]["value"].to_string();
        assert_eq!([set("heartposx"), set("heartposy"), set("mediadisplayposx")], ["12.35", "0", "100"]);
    }

    #[test]
    fn parts_get_settings_for_their_place_once() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::CharacterStage, None).unwrap();
        let p = Project::open(&root).unwrap();
        let new = p.load().unwrap();
        let mut w = p.load().unwrap();
        without_places(&mut w);
        p.save(&mut w).unwrap();
        for _ in 0..2 {
            p.save_display(&Changes::default()).unwrap();
            let now = p.load().unwrap();
            assert_eq!(without_values(&now), without_values(&new));
            let [now, new] = [&now, &new].map(|w| w.project["general"]["properties"].as_object().unwrap());
            assert_eq!(now, new);
            for (_, _, part) in MOVABLE {
                let [x, y] = place_names(part).map(|n| &now[&n]);
                assert_eq!(order(x) + 1, order(y));
                assert!(!now.contains_key(&format!("lock{part}")));
            }
        }
        let properties = &new.project["general"]["properties"];
        assert_eq!(order(&properties["heartposy"]) + 1, order(&properties[HEART_BEAT]));
        // A place that was set stays, and a script changed by hand gets no settings that do nothing
        p.save_display(&Changes { places: [("heart".to_owned(), [0.0, 100.0])].into(), ..Default::default() }).unwrap();
        let mut w = p.load().unwrap();
        w.part("Date/Time").unwrap()["origin"]["script"] = "const PLACED = 0;\n".into();
        w.project["general"]["properties"].as_object_mut().unwrap().retain(|name, _| !name.starts_with("datetimepos"));
        p.save(&mut w).unwrap();
        p.save_display(&Changes::default()).unwrap();
        let places = p.display().unwrap().places;
        assert_eq!(places["heart"], [0.0, 100.0]);
        assert!(!places.contains_key("clock"));
    }

    /// The scene without the first places of the parts, which their scripts do not use.
    fn without_values(w: &Wallpaper) -> Value {
        let mut scene = w.scene.clone();
        for layer in scene["objects"].as_array_mut().unwrap() {
            if MOVABLE.iter().any(|(_, name, _)| layer["name"] == *name) {
                layer["origin"]["value"] = Value::Null;
            }
        }
        scene
    }

    #[test]
    fn scripts_and_shaders_changed_by_hand_stay() {
        let top = tempfile::tempdir().unwrap();
        let p = first_version(&top.path().join("one"));
        let mut w = p.load().unwrap();
        w.part("Heart").unwrap()["origin"]["script"] = "// mine\nexport function update(value) { return value; }".into();
        p.save(&mut w).unwrap();
        let shader = p.wallpaper().join("shaders/effects/audio_bars.frag");
        fs::write(&shader, "// mine").unwrap();

        p.save_display(&Changes { places: [("heart".to_owned(), [1.0, 1.0])].into(), ..Default::default() }).unwrap();
        let shown = p.display().unwrap();
        assert!(!shown.settings.contains_key(HEART_BEAT), "it would do nothing");
        assert!(!shown.places.contains_key("heart") && shown.places.contains_key("clock"));
        assert!(!shown.settings.contains_key("audiobaropacity") && shown.settings.contains_key("heartopacity"));
        assert!(p.load().unwrap().part("Heart").unwrap()["origin"]["script"].as_str().unwrap().starts_with("// mine"));
        assert_eq!(fs::read_to_string(&shader).unwrap(), "// mine");
    }

    #[test]
    fn an_empty_wallpaper_only_has_a_background() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::Empty, None).unwrap();
        let shown = Project::open(&root).unwrap().display().unwrap();
        assert_eq!(shown.settings.keys().collect::<Vec<_>>(), [&"backgroundcolor"]);
        assert!(shown.places.is_empty());
    }
}
