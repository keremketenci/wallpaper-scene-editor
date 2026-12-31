//! The wallpaper project: finds, adds, moves, renames and removes character versions.
//!
//! Every change reads the current scene.json / project.json first and only touches the parts that
//! belong to that version, so changes made in the Wallpaper Engine editor stay. Both files are
//! copied to `backups/` before they are written.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{DynamicImage, GrayImage, RgbImage, RgbaImage};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::accessories::{self, Accessory};
use crate::cutout;
use crate::choose::{self, when};
use crate::items::{self, Item};
use crate::loading;
use crate::motion::{self, Alignment};
use crate::problem::{At, Problem, Result};
use crate::removed::{Instead, PLACE, Stood};
use crate::sizes::{self, Size};
use crate::templates::{self, Start};

/// Switch of a cigarette that is a layer of its own, followed by the number of the version.
const OWN: &str = "cigaretteshow";
/// Switch of the smoke. That of a cigarette with its own switch is also followed by the number.
const SMOKE: &str = "cigarettesmoke";
const SMOKE_ID: u64 = 140;
/// Where the smoke layer is in the template. The smoke starts at the tip; moving the layer in the editor moves it for all.
const SMOKE_AT: (f64, f64) = (990.471436, 823.885681);
/// Smoke position for versions without a cigarette.
const HIDDEN: i64 = -5000;
const BACKUPS: usize = 30;
/// How many removed characters stay in `characters/_removed`, and as many pictures from before an edit.
const REMOVED: usize = 30;
pub(crate) const REMOVED_TIME: &str = "%Y-%m-%d_%H-%M-%S";
pub(crate) const BEFORE_EDIT: &str = " before-edit";
const SMOKE_LOOK: [(&str, &str); 2] = [
    ("materials/cigarette_smoke.json", include_str!("templates/character-stage/materials/cigarette_smoke.json")),
    ("particles/cigarette_smoke.json", include_str!("templates/character-stage/particles/cigarette_smoke.json")),
];
const SMOKE_JS: &str = include_str!("scripts/smoke_position.js");
const CIGARETTE_JS: &str = include_str!("scripts/cigarette_visible.js");
const POSITION_JS: &str = include_str!("scripts/characters_position.js");
const SIZE_JS: &str = include_str!("scripts/characters_size.js");
const ITEM_POSITION_JS: &str = include_str!("scripts/item_position.js");
const ITEM_SCALE_JS: &str = include_str!("scripts/item_scale.js");
const ITEM_ANGLE_JS: &str = include_str!("scripts/item_angle.js");
/// Size of the small picture of the whole screen.
const SMALL: (u32, u32) = (480, 270);
pub const PICTURES: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

/// Centre of a picture on the 1920x1080 scene (y points up) and its scale.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub scale: f64,
}

/// `info.json` of a version.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Info {
    pub id: u64,
    pub label: String,
    pub character: String,
    pub pose: String,
    pub version: String,
    pub size: [u32; 2],
    /// Where smoke starts if the cigarette is part of the picture.
    pub tip: Option<[i64; 2]>,
    /// Things added to the picture.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Item>,
    /// There is no cigarette, also none that can be switched on in Wallpaper Engine.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_cigarette: bool,
    /// What can be taken off, see `accessories.rs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accessories: Vec<Accessory>,
    #[serde(default)]
    pub source_size: Option<[u32; 2]>,
    #[serde(default)]
    pub crop: Option<[i64; 4]>,
    #[serde(default)]
    pub background_limit: Option<u8>,
    /// The picture from the AI was transparent already.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transparent: Option<bool>,
    #[serde(flatten)]
    pub more: Map<String, Value>,
}

/// One selectable picture: `characters/<character>/<pose>/<version>/`.
#[derive(Debug, Clone)]
pub struct Version {
    pub folder: PathBuf,
    /// `<character>/<pose>/<version>`, the folder names
    pub key: String,
    pub info: Info,
}

impl Version {
    pub(crate) fn load(folder: PathBuf, key: String) -> Result<Self> {
        let path = folder.join("info.json");
        let info = serde_json::from_value(read(&path)?).at(&path)?;
        Ok(Self { folder, key, info })
    }
    pub(crate) fn value(&self) -> String {
        self.info.id.to_string()
    }
    /// The finished picture, with the cigarette.
    pub fn picture(&self) -> PathBuf {
        self.folder.join(format!("{}.png", self.key.replace('/', "_")))
    }
    pub fn step(&self, name: &str) -> PathBuf {
        self.folder.join("steps").join(name)
    }
    /// The picture as it came from the AI.
    pub fn original(&self) -> Result<Option<PathBuf>> {
        let steps = self.step("");
        let mut found = Vec::new();
        for entry in fs::read_dir(&steps).at(&steps)? {
            let path = entry.at(&steps)?.path();
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name.starts_with("2_") && is_picture(&path) {
                found.push(path);
            }
        }
        found.sort();
        Ok(found.into_iter().next())
    }
    /// Path below `wallpaper/materials` and `wallpaper/models`, without extension.
    pub(crate) fn asset(&self) -> String {
        asset_name(&self.key)
    }
    /// Corner and size of the cigarette layer, `None` if the cigarette cannot be switched off.
    pub fn cigarette(&self) -> Result<Option<[f64; 3]>> {
        let path = self.folder.join("cigarette.json");
        if !path.exists() {
            return Ok(None);
        }
        serde_json::from_value(read(&path)?["at"].take()).at(&path).map(Some)
    }
    /// The pictures of the layers if the cigarette can be switched off.
    pub(crate) fn cigarette_pictures(&self) -> [PathBuf; 2] {
        [self.step("5_no-cigarette.png"), self.step("5_cigarette-only.png")]
    }
    pub(crate) fn save(&self) -> Result<()> {
        write(&self.folder.join("info.json"), &self.info)
    }
    /// The picture with its items, see `items::draw` for its size.
    pub fn complete(&self) -> Result<RgbaImage> {
        items::draw(self.worn()?, &self.info.items)
    }
    /// Has a cigarette that was added here.
    pub fn smokes(&self) -> bool {
        self.info.items.iter().any(|i| i.kind == items::CIGARETTE)
    }
    /// The cigarette of a picture without one from an older version of this program: near the face,
    /// switched off, but it can be switched on and moved in Wallpaper Engine.
    fn spare(&self) -> Option<Item> {
        let has_one = self.smokes() || self.part_of_picture();
        let [w, h] = self.info.size.map(f64::from);
        (!has_one && !self.info.no_cigarette).then(|| Item {
            kind: items::CIGARETTE.into(), x: w / 2.0, y: h * 0.17, length: h * 0.025, angle: 30.0, thickness: 1.0,
            on: false,
        })
    }
    /// The picture was drawn with a cigarette.
    pub(crate) fn part_of_picture(&self) -> bool {
        self.info.tip.is_some() || self.folder.join("cigarette.json").exists()
    }
    /// After the start of the smoke or the items changed: without both there is no cigarette at all.
    fn note_cigarette(&mut self) {
        self.info.no_cigarette = !self.smokes() && self.info.tip.is_none();
    }
    /// All items that are layers in the wallpaper.
    pub(crate) fn layers(&self) -> impl Iterator<Item = Item> {
        self.info.items.iter().cloned().chain(self.spare())
    }
    /// Its cigarette is not part of the picture, so it has a switch of its own.
    fn own_switch(&self) -> bool {
        self.layers().any(|i| i.kind == items::CIGARETTE) && !self.folder.join("cigarette.json").exists()
    }
    /// Its switch in Wallpaper Engine. Pictures that were drawn with a cigarette share one.
    fn switch(&self) -> String {
        if self.own_switch() { format!("{OWN}{}", self.value()) } else { "cigarette".into() }
    }
    /// Where the smoke starts.
    fn burning(&self) -> Option<[f64; 2]> {
        let added = self.layers().find(|i| i.kind == items::CIGARETTE);
        let added = added.and_then(|i| Some(i.tip(&items::sprite(&i.kind)?)));
        added.or(self.info.tip.map(|t| t.map(|n| n as f64)))
    }
}

fn asset_name(key: &str) -> String {
    let (character, rest) = key.split_once('/').unwrap_or((key, ""));
    format!("characters/{character}/{}", rest.replace('/', "_"))
}

/// Folder name for a typed name: small letters, digits and "-". Letters of other alphabets become a
/// number, so that those names work too and stay different. `slug` in names.ts does the same.
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    let text = text.trim().to_lowercase();
    for c in text.chars() {
        let c = match c {
            'ı' => 'i',
            'ç' => 'c',
            'ğ' => 'g',
            'ö' => 'o',
            'ş' => 's',
            'ü' => 'u',
            '\u{307}' => continue, // the dot that remains of "İ"
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let mut out = out.trim_end_matches('-').to_owned();
    if text.chars().any(|c| c >= '\u{250}' && c.is_alphanumeric()) {
        // FNV-1a
        let number = text.bytes().fold(0x811c_9dc5_u32, |n, b| (n ^ u32::from(b)).wrapping_mul(0x0100_0193));
        let dash = if out.is_empty() { "" } else { "-" };
        out += &format!("{dash}{number:08x}");
    }
    // Windows does not allow these as names of folders
    let port = |name: &str| out.strip_prefix(name).is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
    if ["con", "prn", "aux", "nul"].contains(&out.as_str()) || port("com") || port("lpt") {
        out += "-x";
    }
    out
}

/// Name in the "Character" list of Wallpaper Engine.
pub fn auto_label(character: &str, pose: &str, version: &str) -> String {
    let mut label = format!("{character}: {pose}");
    if slug(version) != "original" {
        let mut letters = version.chars();
        let first = letters.next().map(|c| c.to_lowercase().to_string()).unwrap_or_default();
        label += &format!(", {first}{}", letters.as_str());
    }
    label
}

pub(crate) fn read(path: &Path) -> Result<Value> {
    let text = fs::read_to_string(path).at(path)?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).at(path)
}

/// JSON in the style of Wallpaper Engine: tabs and `"key" : value`.
struct Style(serde_json::ser::PrettyFormatter<'static>);

impl serde_json::ser::Formatter for Style {
    fn begin_array<W: ?Sized + std::io::Write>(&mut self, w: &mut W) -> std::io::Result<()> {
        self.0.begin_array(w)
    }
    fn end_array<W: ?Sized + std::io::Write>(&mut self, w: &mut W) -> std::io::Result<()> {
        self.0.end_array(w)
    }
    fn begin_array_value<W: ?Sized + std::io::Write>(&mut self, w: &mut W, first: bool) -> std::io::Result<()> {
        self.0.begin_array_value(w, first)
    }
    fn end_array_value<W: ?Sized + std::io::Write>(&mut self, w: &mut W) -> std::io::Result<()> {
        self.0.end_array_value(w)
    }
    fn begin_object<W: ?Sized + std::io::Write>(&mut self, w: &mut W) -> std::io::Result<()> {
        self.0.begin_object(w)
    }
    fn end_object<W: ?Sized + std::io::Write>(&mut self, w: &mut W) -> std::io::Result<()> {
        self.0.end_object(w)
    }
    fn begin_object_key<W: ?Sized + std::io::Write>(&mut self, w: &mut W, first: bool) -> std::io::Result<()> {
        self.0.begin_object_key(w, first)
    }
    fn begin_object_value<W: ?Sized + std::io::Write>(&mut self, w: &mut W) -> std::io::Result<()> {
        w.write_all(b" : ")
    }
    fn end_object_value<W: ?Sized + std::io::Write>(&mut self, w: &mut W) -> std::io::Result<()> {
        self.0.end_object_value(w)
    }
}

fn to_text(data: &impl Serialize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let style = Style(serde_json::ser::PrettyFormatter::with_indent(b"\t"));
    data.serialize(&mut serde_json::Serializer::with_formatter(&mut out, style))?;
    out.push(b'\n');
    Ok(out)
}

/// Never leaves a half-written file.
pub(crate) fn write(path: &Path, data: &impl Serialize) -> Result<()> {
    let mut new = path.as_os_str().to_owned();
    new.push(".new");
    let new = PathBuf::from(new);
    let done = to_text(data).and_then(|text| fs::write(&new, text).at(&new)).and_then(|()| fs::rename(&new, path).at(path));
    if done.is_err() {
        let _ = fs::remove_file(&new);
    }
    done
}

fn now(format: &str) -> String {
    chrono::Local::now().format(format).to_string()
}

pub(crate) fn subfolders(folder: &Path) -> Result<Vec<(String, PathBuf)>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).at(folder)? {
        let entry = entry.at(folder)?;
        if entry.path().is_dir() {
            found.push((entry.file_name().to_string_lossy().into_owned(), entry.path()));
        }
    }
    found.sort();
    Ok(found)
}

/// Deletes the oldest folders in `characters/_removed`. Edits and removed characters are counted
/// separately, so many edits never push out a removed character. Anything named differently was not
/// made by this program and stays.
fn forget_oldest(removed: &Path, edits: bool) {
    let time = |name: &str| {
        let (name, edit) = name.strip_suffix(BEFORE_EDIT).map_or((name, false), |n| (n, true));
        let (_, time) = name.rsplit_once(' ')?;
        (edit == edits).then(|| NaiveDateTime::parse_from_str(time, REMOVED_TIME).ok())?
    };
    let mut old: Vec<_> =
        subfolders(removed).unwrap_or_default().into_iter().filter_map(|(name, f)| Some((time(&name)?, f))).collect();
    old.sort();
    for (_, folder) in &old[..old.len().saturating_sub(REMOVED)] {
        // Not worth failing for: it is tried again the next time
        let _ = fs::remove_dir_all(folder);
    }
}

/// A name in `characters/_removed` that is not used yet.
fn free_folder(removed: &Path, key: &str, end: &str) -> PathBuf {
    let (key, mut time) = (key.replace('/', "_"), chrono::Local::now());
    loop {
        let folder = removed.join(format!("{key} {}{end}", time.format(REMOVED_TIME)));
        if !folder.exists() {
            return folder;
        }
        time += chrono::Duration::seconds(1);
    }
}

fn exists_or(path: &Path, remove: fn(&Path) -> std::io::Result<()>) -> Result<()> {
    if path.exists() { remove(path).at(path) } else { Ok(()) }
}

/// Copies a folder; `keep` decides by the path below it.
fn copy_folder(from: &Path, to: &Path, keep: &dyn Fn(&Path) -> bool) -> Result<()> {
    fn copy(from: &Path, to: &Path, below: &Path, keep: &dyn Fn(&Path) -> bool) -> Result<()> {
        fs::create_dir_all(to).at(to)?;
        for entry in fs::read_dir(from).at(from)? {
            let entry = entry.at(from)?;
            let (path, name) = (entry.path(), entry.file_name());
            let below = below.join(&name);
            if !keep(&below) {
                continue;
            }
            if path.is_dir() {
                copy(&path, &to.join(name), &below, keep)?;
            } else {
                fs::copy(&path, to.join(name)).at(&path)?;
            }
        }
        Ok(())
    }
    copy(from, to, Path::new(""), keep)
}

/// Removes empty folders upwards, but never `stop` itself.
pub(crate) fn tidy(mut folder: &Path, stop: &Path) {
    while folder != stop && folder.starts_with(stop) && fs::remove_dir(folder).is_ok() {
        let Some(parent) = folder.parent() else { return };
        folder = parent;
    }
}

/// Everything needed to store a finished cutout.
pub struct NewVersion<'a> {
    pub character: &'a str,
    pub pose: &'a str,
    pub version: &'a str,
    pub label: &'a str,
    pub source: &'a Path,
    pub source_size: [u32; 2],
    /// `None` if the original is large enough.
    pub enlarged: Option<&'a Path>,
    pub plain: &'a RgbImage,
    pub alpha: &'a GrayImage,
    pub crop: [i64; 4],
    /// See `Info`.
    pub tip: Option<[i64; 2]>,
    pub items: Vec<Item>,
    pub limit: Option<u8>,
    pub place: Place,
}

/// How far the end of an item in the mouth is from the left, right, lower and upper edge of the
/// picture on the screen: that is how far it can be moved in Wallpaper Engine.
fn way(v: &Version, item: &Item, scale: f64) -> [f64; 4] {
    let [w, h] = v.info.size.map(f64::from);
    [item.x, w - item.x, h - item.y, item.y].map(|n| (n * scale).max(50.0))
}

fn put(layer: &mut Value, (x, y): (f64, f64), scale: f64) {
    layer["origin"] = format!("{x:.5} {y:.5} 0.00000").into();
    layer["scale"] = format!("{scale:.5} {scale:.5} {scale:.5}").into();
}

/// The layer of a picture, its cigarette or its items.
pub(crate) fn is_character(layer: &Value) -> bool {
    layer["visible"]["user"]["name"] == choose::OLD
        || layer["image"].as_str().is_some_and(|i| i.starts_with("models/characters/") || i.starts_with("models/items/"))
}

/// A value of a layer that is controlled by a script with this text.
pub(crate) fn has_script(value: &Value, text: &str) -> bool {
    value["script"].as_str().is_some_and(|s| s.contains(text))
}

/// The layer all characters are below, so that the settings in Wallpaper Engine can move them.
fn is_group(layer: &Value) -> bool {
    has_script(&layer["origin"], "const TOP = ")
}

/// A setting for one version in Wallpaper Engine: name, text, lowest, highest and normal value,
/// step. Positions go from one end (-100) to the other (100); the scripts know how far that is for the
/// picture and its size. An arrow key moves a slider by one step, and Wallpaper Engine does not accept
/// typed numbers outside of the range.
type Slider = (&'static str, &'static str, f64, f64, f64, f64);
const CHARACTER_SLIDERS: [Slider; 3] = [
    ("characterposx", "Position X", -100.0, 100.0, 0.0, 0.05),
    ("characterposy", "Position Y", -100.0, 100.0, 0.0, 0.05),
    ("charactersize", "Size", 0.2, 3.0, 1.0, 0.01),
];
const CIGARETTE_SLIDERS: [Slider; 4] = [
    ("cigaretteposx", "Cigarette position X", -100.0, 100.0, 0.0, 0.05),
    ("cigaretteposy", "Cigarette position Y", -100.0, 100.0, 0.0, 0.05),
    ("cigarettesize", "Cigarette size", 0.2, 3.0, 1.0, 0.01),
    ("cigaretteangle", "Cigarette angle", -180.0, 180.0, 0.0, 0.5),
];

const SMOKE_SLIDERS: [Slider; 1] = [("cigarettesmokeopacity", "Cigarette smoke opacity", 0.05, 1.0, SMOKE_OPACITY, 0.05)];
/// How strong the smoke is unless something else was chosen. It covers a part of the face.
pub const SMOKE_OPACITY: f64 = 0.6;

/// Is this one of these settings, and of which version?
fn slider_of<'a>(sliders: &[Slider], name: &'a str) -> Option<&'a str> {
    sliders.iter().find_map(|s| number_after(s.0, name))
}
/// The number of the version at the end of the name of a setting.
pub(crate) fn number_after<'a>(start: &str, name: &'a str) -> Option<&'a str> {
    name.strip_prefix(start).filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

/// The positions of the smoke as they are written into its script.
fn smoke_list(all: Map<String, Value>) -> String {
    let mut entries: Vec<_> = all.into_iter().collect();
    entries.sort_by_key(|(k, _)| k.parse::<u64>().unwrap_or(u64::MAX));
    let list: Vec<String> = entries.iter().map(|(k, p)| format!("\"{k}\": {}", p.to_string().replace(',', ", "))).collect();
    format!("{{{}}}", list.join(", "))
}

fn smoke_script(all: Map<String, Value>) -> String {
    SMOKE_JS.replace("%opacity", &SMOKE_OPACITY.to_string()).replace("%s", &smoke_list(all))
}

/// The script of a cigarette layer: shown for this version while `switch` is on.
fn shown_with(switch: &str, v: &Version) -> String {
    CIGARETTE_JS.replace("%setting", switch).replace("%s", &v.value())
}

/// See `shown_with`.
fn shows(script: &str, v: &Version) -> bool {
    script.contains(&format!("character === '{}'", v.value()))
}

pub(crate) fn order(property: &Value) -> i64 {
    property["order"].as_i64().unwrap_or(0)
}

/// Puts the settings of these versions right after the place `after`, and takes out those of
/// others. They are shown while the version is chosen and its `switch`, if there is one, is on.
fn put_sliders(
    properties: &mut Map<String, Value>, sliders: &[Slider], after: i64, ids: &[String], versions: &[Version],
    switch: impl Fn(&str) -> Option<String>,
) {
    properties.retain(|name, _| slider_of(sliders, name).is_none_or(|id| ids.iter().any(|i| i == id)));
    if ids.is_empty() {
        return;
    }
    let first = after + 1;
    let count = sliders.len() as i64;
    let other = |name: &str| slider_of(sliders, name).is_none();
    // The settings below move down if there is no room yet
    if properties.iter().any(|(name, p)| other(name) && (first..first + count).contains(&order(p))) {
        for (_, p) in properties.iter_mut().filter(|(name, p)| other(name) && order(p) >= first) {
            p["order"] = (order(p) + count).into();
        }
    }
    for id in ids {
        for ((name, text, min, max, value, step), order) in sliders.iter().zip(first..) {
            let decimals = if *step == 1.0 { 0 } else if *step >= 0.1 { 1 } else { 2 };
            let number = |n: f64| if decimals == 0 { json!(n as i64) } else { json!(n) };
            let more = switch(id).map(|s| format!(" && {s}.value")).unwrap_or_default();
            let slider = properties.entry(format!("{name}{id}")).or_insert_with(|| json!({
                "condition": "", "fraction": decimals > 0, "index": 0,
                "max": number(*max), "min": number(*min), "order": 0, "precision": decimals,
                "step": number(*step), "text": text, "type": "slider",
                "value": number(*value),
            }));
            slider["condition"] = format!("{}{more}", when(versions, id)).into();
            slider["order"] = order.into();
        }
    }
}

/// The smoke layer: its index, its positions per version and its own origin.
type Smoke = (usize, Map<String, Value>, (f64, f64));

/// scene.json and project.json, loaded fresh for every change.
pub(crate) struct Wallpaper {
    pub(crate) scene: Value,
    pub(crate) project: Value,
}

impl Wallpaper {
    pub(crate) fn read(scene: &Path, project: &Path) -> Result<Self> {
        let mut w = Self { scene: read(scene)?, project: read(project)? };
        let good = w.scene["objects"].is_array()
            && w.has_characters();
        let folder = scene.parent().unwrap_or(scene);
        if !good {
            return Err(Problem::new("notThisWallpaper", folder.display()));
        }
        w.count_normally();
        w.unpack();
        w.rename_heart();
        Ok(w)
    }
    pub(crate) fn objects(&self) -> &Vec<Value> {
        self.scene["objects"].as_array().expect("checked when loading")
    }
    pub(crate) fn objects_mut(&mut self) -> &mut Vec<Value> {
        self.scene["objects"].as_array_mut().expect("checked when loading")
    }
    /// See `is_group`.
    pub(crate) fn group_mut(&mut self) -> Option<&mut Value> {
        self.objects_mut().iter_mut().find(|o| is_group(o))
    }

    /// The layer with the picture, so renaming it in the editor does no harm.
    pub(crate) fn layer(&self, v: &Version) -> Option<usize> {
        self.objects().iter().position(|o| {
            // Up to version 1.14 the setting "Character" was bound to the layers
            let user = &o["visible"]["user"];
            let condition = &user["condition"];
            let old = user["name"] == choose::OLD && (condition == &v.value() || condition.as_u64() == Some(v.info.id));
            old || choose::shows_picture(o, &v.asset())
        })
    }
    pub(crate) fn cigarette_layer(&self, v: &Version) -> Option<usize> {
        let model = format!("models/{}_cigarette.json", v.asset());
        self.objects().iter().position(|o| o["image"] == model.as_str())
    }
    /// The layers of its items.
    fn is_item(layer: &Value, v: &Version) -> bool {
        layer["image"].as_str().is_some_and(|i| i.starts_with("models/items/"))
            && layer["visible"]["script"].as_str().is_some_and(|s| shows(s, v))
    }
    pub(crate) fn place_of(&self, v: &Version) -> Result<Place> {
        let numbers = |o: &Value, key: &str| -> Vec<f64> {
            o[key].as_str().unwrap_or("").split_whitespace().filter_map(|n| n.parse().ok()).collect()
        };
        let missing = || Problem::new("noLayer", &v.info.label);
        let o = &self.objects()[self.layer(v).ok_or_else(missing)?];
        match (numbers(o, "origin").as_slice(), numbers(o, "scale").first()) {
            ([x, y, ..], Some(scale)) => Ok(Place { x: *x, y: *y, scale: *scale }),
            _ => Err(missing()),
        }
    }

    fn smoke(&self) -> Option<Smoke> {
        let i = self.objects().iter().position(|o| o["id"] == SMOKE_ID)?;
        let origin = &self.objects()[i]["origin"];
        let (_, rest) = origin["script"].as_str()?.split_once("const SMOKE = ")?;
        let all = serde_json::from_str(rest.split_once(';')?.0).ok()?;
        let mut base = origin["value"].as_str()?.split_whitespace().map(|n| n.parse().unwrap_or(0.0));
        Some((i, all, (base.next()?, base.next()?)))
    }
    fn set_smoke(&mut self, value: &str, position: Option<Value>) {
        let Some((i, mut all, _)) = self.smoke() else { return };
        all.shift_remove(value);
        if let Some(p) = position {
            all.insert(value.to_owned(), p);
        }
        self.objects_mut()[i]["origin"]["script"] = smoke_script(all).into();
    }

    /// Moves the picture, its cigarette, its items and its smoke.
    pub(crate) fn place(&mut self, v: &Version, p: Place) -> Result<()> {
        let layer = self.layer(v).ok_or_else(|| Problem::new("noLayer", &v.info.label))?;
        let [w, h] = v.info.size.map(f64::from);
        let at = |x: f64, y: f64| (p.x + (x - w / 2.0) * p.scale, p.y - (y - h / 2.0) * p.scale);
        put(&mut self.objects_mut()[layer], (p.x, p.y), p.scale);
        if let (Some(i), Some([x, y, n])) = (self.cigarette_layer(v), v.cigarette()?) {
            put(&mut self.objects_mut()[i], at(x + n / 2.0, y + n / 2.0), p.scale);
        }
        self.place_items(v, p.scale, at);
        self.place_smoke(v, p);
        Ok(())
    }

    /// The smoke of a version whose picture is at this place.
    fn place_smoke(&mut self, v: &Version, p: Place) {
        let [w, h] = v.info.size.map(f64::from);
        let at = |x: f64, y: f64| (p.x + (x - w / 2.0) * p.scale, p.y - (y - h / 2.0) * p.scale);
        let short = |n: f64| format!("{n:.2}").parse::<f64>().unwrap_or(n);
        let smoke = match (v.burning(), self.smoke()) {
            (Some([x, y]), Some((_, _, base))) => {
                let smoke = |(x, y): (f64, f64)| [short(x + base.0 - SMOKE_AT.0), short(y + base.1 - SMOKE_AT.1)];
                let mut numbers = smoke(at(x, y)).to_vec();
                if let Some(i) = v.layers().find(|i| i.kind == items::CIGARETTE) {
                    numbers.extend(smoke(at(i.x, i.y)));
                    numbers.extend(way(v, &i, p.scale).map(short));
                    numbers.push(if v.own_switch() { 1.0 } else { 0.0 });
                }
                json!(numbers)
            }
            _ => json!([0, HIDDEN]),
        };
        self.set_smoke(&v.value(), Some(smoke));
    }

    /// Sets what is shown at first. A new switch gets it when it is made.
    fn switch_items(&mut self, v: &Version) {
        let on = v.info.items.iter().any(|i| i.kind == items::CIGARETTE && i.on);
        if v.own_switch() && let Some(switch) = self.project["general"]["properties"].get_mut(v.switch()) {
            switch["value"] = on.into();
        }
    }

    /// Makes the layers of the items again, right in front of the picture. `at` tells where a point
    /// of the picture is on the screen.
    fn place_items(&mut self, v: &Version, scale: f64, at: impl Fn(f64, f64) -> (f64, f64)) {
        let mut old = Vec::new();
        self.objects_mut().retain(|o| {
            let item = Self::is_item(o, v);
            if item {
                old.push(o["id"].clone());
            }
            !item
        });
        let Some(mut behind) = self.cigarette_layer(v).max(self.layer(v)) else { return };
        for (item, s) in v.layers().filter_map(|i| items::sprite(&i.kind).map(|s| (i, s))) {
            behind += 1;
            // For now only cigarettes, so they all follow a setting "Cigarette"
            let visible = json!({ "script": shown_with(&v.switch(), v), "value": false });
            self.new_layer(&format!("items/{}", item.kind), s.size, visible, behind);
            let layer = &mut self.objects_mut()[behind];
            if let Some(id) = old.pop() {
                layer["id"] = id;
            }
            let ([x, y], angle) = (item.middle(&s), -item.angle.to_radians());
            let (x, y) = at(x, y);
            let start = at(item.x, item.y);
            let [along, across] = item.scale(&s).map(|n| n * scale);
            // The scripts apply the settings of Wallpaper Engine
            let (sin, cos) = (-angle).sin_cos();
            let away = (x - start.0, y - start.1);
            let middle = (away.0 * cos - away.1 * sin, away.0 * sin + away.1 * cos);
            let way = way(v, &item, scale).map(|n| format!("{n:.2}")).join(", ");
            let script = |text: &str| {
                text.replace("%id", &v.value())
                    .replace("%way", &way)
                    .replace("%start", &format!("{:.3}, {:.3}", start.0, start.1))
                    .replace("%middle", &format!("{:.3}, {:.3}", middle.0, middle.1))
                    .replace("%scale", &format!("{along:.5}, {across:.5}"))
                    .replace("%angle", &format!("{angle:.5}"))
            };
            layer["name"] = format!("{}_{}", v.asset().trim_start_matches("characters/"), item.kind).into();
            layer["origin"] = json!({ "script": script(ITEM_POSITION_JS), "value": format!("{x:.5} {y:.5} 0.00000") });
            layer["scale"] = json!({ "script": script(ITEM_SCALE_JS), "value": format!("{along:.5} {across:.5} {along:.5}") });
            layer["angles"] = json!({ "script": script(ITEM_ANGLE_JS), "value": format!("0.00000 0.00000 {angle:.5}") });
        }
    }

    /// Settings for the position and size of every version in Wallpaper Engine. Only those of the
    /// chosen one are shown there.
    fn adjustable(&mut self, versions: &[Version]) {
        self.renew_scripts(versions);
        let places: Vec<_> = versions.iter().filter_map(|v| Some((v, self.place_of(v).ok()?))).collect();
        // Older versions of this program let it start in the middle of the cigarette
        for (v, p) in &places {
            self.place_smoke(v, *p);
        }
        let short = |n: f64| format!("{n:.2}");
        let top = |(v, p): &(&Version, Place)| {
            let [w, h] = v.info.size.map(|n| f64::from(n) * p.scale);
            format!("\"{}\": [{}]", v.value(), [p.x, p.y + h / 2.0, w, h].map(short).join(", "))
        };
        let list: Vec<String> = places.iter().map(top).collect();
        let script = POSITION_JS.replace("%s", &format!("{{{}}}", list.join(", ")));
        if let Some(group) = self.group_mut() {
            group["origin"]["script"] = script.into();
            if has_script(&group["scale"], "charactersize") {
                group["scale"]["script"] = SIZE_JS.into();
            }
        } else if let Some(first) = self.objects().iter().position(is_character) {
            let id = self.new_id();
            self.objects_mut().insert(first, json!({
                "angles": "0.00000 0.00000 0.00000", "id": id, "name": "Characters",
                "origin": { "script": script, "value": "0.00000 0.00000 0.00000" },
                "scale": { "script": SIZE_JS, "value": "1.00000 1.00000 1.00000" }, "visible": true,
            }));
        }
        if let Some(group) = self.objects().iter().find(|o| is_group(o)).map(|o| o["id"].clone()) {
            for layer in self.objects_mut().iter_mut().filter(|o| is_character(o) || o["id"] == SMOKE_ID) {
                // Somebody may have put it below another layer in the editor
                if layer["parent"].is_null() {
                    layer["parent"] = group.clone();
                }
            }
        }

        let Some(properties) = self.project["general"]["properties"].as_object_mut() else { return };
        let all: Vec<String> = places.iter().map(|(v, _)| v.value()).collect();
        let smoke = properties.get(SMOKE).map(|s| (order(s), s["value"].clone()));
        let own: Vec<String> = places.iter().filter(|(v, _)| v.own_switch()).map(|(v, _)| v.value()).collect();
        let smoking: Vec<String> =
            places.iter().filter(|(v, _)| v.smokes() || v.spare().is_some()).map(|(v, _)| v.value()).collect();
        // The shared switch is only for those that were drawn with a cigarette. Wallpaper Engine always shows
        // a setting whose condition is longer than 2048 characters, so there must not be one that names them all
        let (shared, others): (Vec<_>, Vec<_>) = places.iter().partition(|(v, _)| v.part_of_picture() && !v.own_switch());
        let each = |list: &[&(&Version, Place)]| -> Vec<String> { list.iter().map(|(v, _)| when(versions, &v.value())).collect() };
        let shared_only = if others.is_empty() {
            None
        } else if shared.is_empty() {
            Some("false".to_owned())
        } else {
            let one_of = match each(&shared).as_slice() {
                [one] => one.clone(),
                more => format!("({})", more.iter().map(|w| format!("({w})")).collect::<Vec<_>>().join(" || ")),
            };
            let none_of = each(&others).iter().map(|w| format!("!({w})")).collect::<Vec<_>>().join(" && ");
            Some(if none_of.len() < one_of.len() { none_of } else { one_of })
        };
        let after = Self::last_choice(properties);
        put_sliders(properties, &CHARACTER_SLIDERS, after, &all, versions, |_| None);
        if !smoking.is_empty() && !properties.contains_key("cigarette") {
            // Among the accessories, see `accessories/effect.rs`
            let at = Self::after_character(properties);
            motion::make_room(properties, at);
            properties.insert("cigarette".into(), json!({
                "index": 0, "order": at, "text": "Cigarette", "type": "bool", "value": true,
            }));
        }
        // All at the same place, only the one of the chosen version is shown
        properties.retain(|name, _| number_after(OWN, name).is_none_or(|id| own.iter().any(|i| i == id)));
        if let Some(switch) = properties.get_mut("cigarette").and_then(Value::as_object_mut) {
            match &shared_only {
                None => drop(switch.shift_remove("condition")),
                Some(condition) => drop(switch.insert("condition".into(), condition.clone().into())),
            }
        }
        // No cigarette, no smoke
        properties.retain(|name, _| number_after(SMOKE, name).is_none_or(|id| smoke.is_some() && own.iter().any(|i| i == id)));
        if properties.contains_key("cigarette") && let Some((_, first)) = &smoke {
            let shared_only = shared_only.map(|only| only + " && ").unwrap_or_default();
            properties[SMOKE]["condition"] = format!("{shared_only}cigarette.value").into();
            for id in &own {
                let switch = properties.entry(format!("{SMOKE}{id}")).or_insert_with(|| json!({
                    "condition": "", "index": 0, "order": 0, "text": "Cigarette smoke", "type": "bool", "value": first,
                }));
                switch["condition"] = format!("{} && {OWN}{id}.value", when(versions, id)).into();
            }
        }
        let after = properties.get("cigarette").map_or(0, order);
        put_sliders(properties, &CIGARETTE_SLIDERS, after, &smoking, versions, |id| {
            Some(if own.iter().any(|i| i == id) { format!("{OWN}{id}") } else { "cigarette".into() })
        });
        if let Some(at) = properties.get("cigarette").map(order) {
            for (v, _) in places.iter().filter(|(v, _)| v.own_switch()) {
                let own = properties.entry(v.switch()).or_insert_with(|| json!({
                    "condition": "", "index": 0, "order": 0, "text": "Cigarette", "type": "bool",
                    "value": v.info.items.iter().any(|i| i.kind == items::CIGARETTE && i.on),
                }));
                own["order"] = at.into();
                own["condition"] = when(versions, &v.value()).into();
            }
        }
        // They moved together with the shared one
        if let Some(at) = properties.get(SMOKE).map(order) {
            for (_, own) in properties.iter_mut().filter(|(name, _)| number_after(SMOKE, name).is_some()) {
                own["order"] = at.into();
            }
            let burning: Vec<String> = places.iter().filter(|(v, _)| v.burning().is_some()).map(|(v, _)| v.value()).collect();
            put_sliders(properties, &SMOKE_SLIDERS, at, &burning, versions, |id| {
                Some(match own.iter().any(|i| i == id) {
                    true => format!("{OWN}{id}.value && {SMOKE}{id}"),
                    false => format!("cigarette.value && {SMOKE}"),
                })
            });
        }
    }

    /// The place below the lists and the sliders of the characters.
    pub(crate) fn after_character(properties: &Map<String, Value>) -> i64 {
        let sliders = properties.iter().filter(|(name, _)| slider_of(&CHARACTER_SLIDERS, name).is_some());
        sliders.map(|(_, p)| order(p)).max().unwrap_or_else(|| Self::last_choice(properties)) + 1
    }

    /// Older versions of this program wrote other scripts for the smoke and the cigarettes.
    fn renew_scripts(&mut self, versions: &[Version]) {
        if let Some((i, all, _)) = self.smoke() {
            let layer = &mut self.objects_mut()[i];
            layer["origin"]["script"] = smoke_script(all).into();
            // The script knows which switch counts
            if layer["visible"]["user"] == SMOKE {
                layer["visible"] = true.into();
            }
        }
        for v in versions {
            for layer in self.objects_mut() {
                let Some(script) = layer["visible"]["script"].as_str() else { continue };
                if !shows(script, v) {
                    continue;
                }
                let setting = script.split_once("SETTING = '").and_then(|(_, rest)| rest.split_once('\''));
                // The first ones had only one setting
                let new = shown_with(setting.map_or("cigarette", |(setting, _)| setting), v);
                layer["visible"]["script"] = new.into();
            }
        }
    }

    /// The highest number of a layer, an effect or a pass of one.
    pub(crate) fn top_id(&self) -> u64 {
        fn top(value: &Value) -> u64 {
            let below = |key: &str| value[key].as_array().into_iter().flatten().map(top).max().unwrap_or(0);
            value["id"].as_u64().unwrap_or(0).max(below("effects")).max(below("passes"))
        }
        self.objects().iter().filter(|o| !sizes::is_screen(o)).map(top).max().unwrap_or(0)
    }
    fn new_id(&self) -> u64 {
        self.top_id() + 1
    }
    /// Adds an image layer in front of the first `behind` layers.
    fn new_layer(&mut self, asset: &str, size: [f64; 2], visible: Value, behind: usize) {
        let id = self.new_id();
        let name = asset.split_once('/').map_or(asset, |(_, name)| name);
        let layer = json!({
            "disablepropagation": false, "id": id, "image": format!("models/{asset}.json"), "name": name,
            "origin": "0.00000 0.00000 0.00000", "scale": "1.00000 1.00000 1.00000",
            "size": format!("{:.5} {:.5}", size[0], size[1]), "visible": visible,
        });
        self.objects_mut().insert(behind, layer);
    }
    /// Number of layers behind a new picture: all up to the last character. Without any character
    /// only the images at the very back, so that it does not cover a clock.
    fn behind_new(&self) -> usize {
        let last = self.objects().iter().rposition(is_character);
        last.map_or_else(|| self.objects().iter().take_while(|o| o["image"].is_string() || is_group(o)).count(), |i| i + 1)
    }

    /// Takes out everything that belongs to characters.
    fn clear(&mut self) {
        self.objects_mut().retain(|o| !is_character(o));
        for value in self.smoke().into_iter().flat_map(|(_, all, _)| all.into_iter().map(|(k, _)| k)) {
            self.set_smoke(&value, None);
        }
        // No smoke while there is no character
        self.set_smoke("", Some(json!([0, HIDDEN])));
        self.choices(&[]);
        self.adjustable(&[]);
        let _ = self.motions(&[]);
        let _ = self.accessories(&[]);
        self.changes(&[]);
        self.nobody();
    }
}

fn small(v: &Version, place: Place) -> Result<RgbaImage> {
    let k = f64::from(SMALL.0) / 1920.0;
    let picture = DynamicImage::from(v.complete()?);
    let [w, h] = [picture.width(), picture.height()].map(|n| (f64::from(n) * place.scale * k).round().max(1.0));
    let picture = picture.resize_exact(w as u32, h as u32, image::imageops::FilterType::Triangle);
    let mut screen = RgbaImage::new(SMALL.0, SMALL.1);
    let corner = [place.x * k - w / 2.0, (1080.0 - place.y) * k - h / 2.0].map(|n| n.round() as i64);
    image::imageops::overlay(&mut screen, &picture, corner[0], corner[1]);
    Ok(screen)
}

#[derive(Debug, Clone)]
pub struct Project {
    pub root: PathBuf,
}

impl Project {
    /// The project folder, if this is one.
    pub fn open(root: &Path) -> Option<Self> {
        let p = Self { root: root.to_owned() };
        (p.scene().is_file() && p.settings().is_file() && p.characters().is_dir()).then_some(p)
    }
    /// Makes a new project in a folder that does not exist yet, see `library::create`.
    pub(crate) fn create(root: &Path, title: &str, start: Start, size: Option<Size>) -> Result<()> {
        let p = Self { root: root.to_owned() };
        for folder in [p.characters(), p.inbox(), p.wallpaper()] {
            fs::create_dir_all(&folder).at(&folder)?;
        }
        let template = |[scene, project]: [&str; 2]| -> Result<Wallpaper> {
            Ok(Wallpaper { scene: serde_json::from_str(scene)?, project: serde_json::from_str(project)? })
        };
        let mut w = match start {
            Start::Copy(from) => {
                let preview = read(&from.settings())?["preview"].as_str().map(PathBuf::from);
                let characters = ["materials", "models"].map(|f| Path::new(f).join("characters"));
                // Made for the characters, and when it was published with them
                let package = [PathBuf::from("scene.pkg"), PathBuf::from(loading::TEXTURES)];
                let keep = |path: &Path| !characters.iter().chain(&preview).chain(&package).any(|p| p == path);
                copy_folder(&from.wallpaper(), &p.wallpaper(), &keep)?;
                from.load()?
            }
            Start::CharacterStage => {
                templates::write_character_stage(&p.wallpaper())?;
                template(templates::CHARACTER_STAGE)?
            }
            Start::Empty => template(templates::EMPTY)?,
        };
        w.clear();
        if let Some(size) = size {
            w.set_size(size)?;
        }
        w.project["title"] = title.into();
        if let Some(settings) = w.project.as_object_mut() {
            // A copy is not the published wallpaper: it gets its own preview, text and rating
            let own = ["preview", "workshopid", "workshopurl", "description", "tags", "contentrating", "ratingsex", "ratingviolence"];
            for key in own {
                settings.shift_remove(key);
            }
        }
        write(&p.scene(), &w.packed())?;
        write(&p.settings(), &w.project)
    }
    /// Copies everything with its characters into a folder that does not exist yet, see `library::copy_in_size`.
    pub(crate) fn copy_all(&self, root: &Path, size: Size) -> Result<()> {
        let p = Self { root: root.to_owned() };
        fs::create_dir_all(p.inbox()).at(&p.inbox())?;
        copy_folder(&self.characters(), &p.characters(), &|path| path != Path::new("_removed"))?;
        copy_folder(&self.wallpaper(), &p.wallpaper(), &|path| path != Path::new("scene.pkg"))?;
        let mut w = self.load()?;
        w.set_size(size)?;
        if let Some(settings) = w.project.as_object_mut() {
            // Otherwise publishing it would replace the other one
            for key in ["workshopid", "workshopurl"] {
                settings.shift_remove(key);
            }
        }
        write(&p.scene(), &w.packed())?;
        write(&p.settings(), &w.project)
    }
    /// Everything else stays, also its page on the Workshop.
    pub fn change_size(&self, size: Size) -> Result<()> {
        let mut w = self.load()?;
        w.set_size(size)?;
        self.save(&mut w)
    }
    /// Width and height of the scene.
    pub fn size(&self) -> Option<Size> {
        sizes::size_of(&read(&self.scene()).ok()?)
    }
    /// Name of the wallpaper in Wallpaper Engine.
    pub fn title(&self) -> String {
        let title = || Some(read(&self.settings()).ok()?["title"].as_str()?.to_owned());
        title().unwrap_or_else(|| self.root.file_name().unwrap_or_default().to_string_lossy().into_owned())
    }
    /// Whether the scene has cigarette smoke.
    pub fn has_smoke(&self) -> Result<bool> {
        Ok(self.load()?.smoke().is_some())
    }
    /// Small picture of the screen with the character that is chosen at first, without background.
    pub fn small(&self) -> Result<RgbaImage> {
        let w = self.load()?;
        let versions = self.versions()?;
        let v = w.chosen(&versions).ok_or_else(|| Problem::new("noPicture", ""))?;
        small(v, w.place_of(v)?)
    }
    pub fn inbox(&self) -> PathBuf {
        self.root.join("inbox")
    }
    pub(crate) fn characters(&self) -> PathBuf {
        self.root.join("characters")
    }
    pub fn wallpaper(&self) -> PathBuf {
        self.root.join("wallpaper")
    }
    fn scene(&self) -> PathBuf {
        self.wallpaper().join("scene.json")
    }
    fn settings(&self) -> PathBuf {
        self.wallpaper().join("project.json")
    }

    pub(crate) fn load(&self) -> Result<Wallpaper> {
        Wallpaper::read(&self.scene(), &self.settings())
    }
    pub(crate) fn save(&self, w: &mut Wallpaper) -> Result<()> {
        let versions = self.versions()?;
        for v in versions.iter().filter(|v| v.spare().is_some()) {
            // Added by an older version of this program
            let Ok(place) = w.place_of(v) else { continue };
            if !w.objects().iter().any(|o| Wallpaper::is_item(o, v)) {
                self.put_items(v)?;
                w.place(v, place)?;
            }
        }
        w.choices(&versions);
        w.adjustable(&versions);
        self.renew_motions(w, &versions)?;
        w.motions(&versions)?;
        w.accessories(&versions)?;
        if self.wallpaper().join(accessories::EFFECT).exists() {
            self.put_accessory_effect()?;
        }
        if self.wallpaper().join(motion::EFFECT).exists() {
            self.put_motion_effect()?;
        }
        w.changes(&versions);
        w.background_category();
        w.nobody();
        w.renew_order();
        let backups = self.root.join("backups");
        let folder = backups.join(now("%Y-%m-%d_%H-%M-%S-%6f"));
        fs::create_dir_all(&folder).at(&folder)?;
        for file in ["scene.json", "project.json"] {
            fs::copy(self.wallpaper().join(file), folder.join(file)).at(&folder)?;
        }
        let old = subfolders(&backups)?;
        for (_, folder) in &old[..old.len().saturating_sub(BACKUPS)] {
            fs::remove_dir_all(folder).at(folder)?;
        }
        let named = self.wallpaper().join(loading::TEXTURES);
        let named_before = fs::read(&named).ok();
        if let Some(textures) = w.textures() {
            write(&named, &textures)?;
        }
        self.attach_smoke(w)?;
        write(&self.scene(), &w.packed())?;
        let done = write(&self.settings(), &w.project);
        if done.is_err() {
            // Both or none
            let _ = fs::copy(folder.join("scene.json"), self.scene());
            let _ = named_before.map_or_else(|| fs::remove_file(&named), |before| fs::write(&named, before));
        }
        done
    }

    /// In wallpapers from before version 2.1.1 the smoke stayed where it was on the screen while the character
    /// moved on. Now it belongs to its layer, whose scale then also counts for what was in pixels of the screen.
    /// It also covered the face and could hardly be seen at the tip: unless it was changed, it gets the new look.
    fn attach_smoke(&self, w: &Wallpaper) -> Result<()> {
        let Some((i, ..)) = w.smoke() else { return Ok(()) };
        let layer = &w.objects()[i];
        let scale = layer["scale"].as_str().and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok());
        let (Some(file), Some(scale)) = (layer["particle"].as_str(), scale) else { return Ok(()) };
        let path = self.wallpaper().join(file);
        if !path.exists() || scale <= 0.0 {
            return Ok(());
        }
        let mut smoke = read(&path)?;
        let flags = smoke["flags"].as_u64().unwrap_or(0);
        if flags & 1 == 0 {
            return Ok(());
        }
        let is = |name: &str, values: [f64; 2]| {
            let part = smoke["initializer"].as_array().into_iter().flatten().find(|p| p["name"] == name);
            part.is_some_and(|p| ["min", "max"].map(|k| p[k].as_f64()) == values.map(Some))
        };
        if file == SMOKE_LOOK[1].0 && is("sizerandom", [45.0, 85.0]) && is("lifetimerandom", [1.3, 1.3]) {
            return SMOKE_LOOK.iter().try_for_each(|(file, look)| {
                let path = self.wallpaper().join(file);
                fs::write(&path, look).at(&path)
            });
        }
        smoke["flags"] = (flags & !1).into();
        let larger = |n: f64| json!((n / scale).round() as i64);
        for (list, name, keys) in [
            ("initializer", "sizerandom", ["min", "max"]),
            ("operator", "movement", ["gravity", ""]),
            ("operator", "controlpointattract", ["scale", "threshold"]),
        ] {
            for part in smoke[list].as_array_mut().into_iter().flatten().filter(|p| p["name"] == name) {
                for key in keys {
                    let new = match &part[key] {
                        Value::Number(n) => larger(n.as_f64().unwrap_or(0.0)),
                        Value::String(all) => {
                            let all = all.split_whitespace().filter_map(|n| n.parse().ok()).map(larger);
                            all.map(|n| n.to_string()).collect::<Vec<_>>().join(" ").into()
                        }
                        _ => continue,
                    };
                    part[key] = new;
                }
            }
        }
        write(&path, &smoke)
    }

    /// Color behind the character in the wallpaper.
    pub fn background(&self) -> [u8; 3] {
        let color = || -> Option<[u8; 3]> {
            let p = read(&self.settings()).ok()?;
            let text = p["general"]["properties"]["backgroundcolor"]["value"].as_str()?.to_owned();
            let v: Vec<u8> =
                text.split_whitespace().filter_map(|n| Some((n.parse::<f64>().ok()? * 255.0).round() as u8)).collect();
            v.try_into().ok()
        };
        color().unwrap_or([21, 33, 31])
    }

    /// Pictures waiting in the inbox.
    pub fn waiting(&self) -> Result<Vec<String>> {
        let inbox = self.inbox();
        fs::create_dir_all(&inbox).at(&inbox)?;
        let mut names = Vec::new();
        for entry in fs::read_dir(&inbox).at(&inbox)? {
            let path = entry.at(&inbox)?.path();
            if path.is_file() && is_picture(&path) {
                names.extend(path.file_name().map(|n| n.to_string_lossy().into_owned()));
            }
        }
        names.sort_by_key(|n| n.to_lowercase());
        Ok(names)
    }

    /// All versions: characters by name, poses in the order they were added, their versions together.
    pub fn versions(&self) -> Result<Vec<Version>> {
        let mut found = Vec::new();
        for (character, folder) in subfolders(&self.characters())? {
            if character.starts_with('_') {
                continue;
            }
            for (pose, folder) in subfolders(&folder)? {
                for (version, folder) in subfolders(&folder)? {
                    if folder.join("info.json").exists() {
                        found.push(Version::load(folder, format!("{character}/{pose}/{version}"))?);
                    }
                }
            }
        }
        let pose = |v: &Version| v.key.rsplit_once('/').map(|(p, _)| p.to_owned()).unwrap_or_default();
        let mut first = HashMap::<String, u64>::new();
        for v in &found {
            let id = first.entry(pose(v)).or_insert(v.info.id);
            *id = v.info.id.min(*id);
        }
        found.sort_by_key(|v| (v.key.split('/').next().unwrap_or("").to_owned(), first[&pose(v)], v.info.id));
        Ok(found)
    }
    pub fn version(&self, key: &str) -> Result<Version> {
        self.versions()?.into_iter().find(|v| v.key == key).ok_or_else(|| Problem::new("gone", key))
    }
    /// See `Wallpaper::make_default`.
    pub fn make_default(&self, key: &str, start: bool) -> Result<()> {
        let v = self.version(key)?;
        let mut w = self.load()?;
        w.make_default(&self.versions()?, &v, start);
        self.save(&mut w)
    }
    pub fn place_of(&self, v: &Version) -> Result<Place> {
        self.load()?.place_of(v)
    }
    /// Its items as they are in the wallpaper. The switch may have been changed in its editor.
    pub fn items_of(&self, v: &Version) -> Result<Vec<Item>> {
        let lit = v.own_switch() && self.load()?.project["general"]["properties"][v.switch()]["value"] == true;
        Ok(v.layers().map(|i| Item { on: if i.kind == items::CIGARETTE { lit } else { i.on }, ..i }).collect())
    }

    /// How strong the smoke of a version is at first.
    pub fn smoke_opacity(&self, v: &Version) -> Result<f64> {
        let setting = format!("{}{}", SMOKE_SLIDERS[0].0, v.value());
        Ok(self.load()?.project["general"]["properties"][setting]["value"].as_f64().unwrap_or(SMOKE_OPACITY))
    }
    /// Does nothing without smoke.
    pub fn set_smoke_opacity(&self, key: &str, opacity: f64) -> Result<()> {
        let mut w = self.load()?;
        let (name, _, min, max, ..) = SMOKE_SLIDERS[0];
        let setting = format!("{name}{}", self.version(key)?.value());
        let opacity = (opacity.clamp(min, max) * 100.0).round() / 100.0;
        match w.project["general"]["properties"].get_mut(setting) {
            Some(setting) if setting["value"].as_f64() != Some(opacity) => setting["value"] = opacity.into(),
            _ => return Ok(()),
        }
        self.save(&mut w)
    }

    /// Picture, material, texture settings, built texture and model of an asset.
    fn asset_files(&self, asset: &str) -> [PathBuf; 5] {
        [("materials", "png"), ("materials", "json"), ("materials", "tex-json"), ("materials", "tex"), ("models", "json")]
            .map(|(folder, ext)| self.wallpaper().join(folder).join(format!("{asset}.{ext}")))
    }
    pub(crate) fn remove_asset(&self, asset: &str) -> Result<()> {
        for file in self.asset_files(asset) {
            exists_or(&file, |p| fs::remove_file(p))?;
            for folder in ["materials", "models"] {
                tidy(file.parent().unwrap_or(&file), &self.wallpaper().join(folder).join("characters"));
            }
        }
        Ok(())
    }
    /// Copies a picture into the wallpaper. Its old .tex is removed, Wallpaper Engine builds a new
    /// one when it opens the wallpaper.
    pub(crate) fn put_asset(&self, asset: &str, png: &Path) -> Result<()> {
        self.put_asset_data(asset, &fs::read(png).at(png)?)
    }
    pub(crate) fn put_asset_image(&self, asset: &str, picture: &RgbaImage) -> Result<()> {
        let mut png = Vec::new();
        let fast = PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Adaptive);
        picture.write_with_encoder(fast).at(&self.asset_files(asset)[0])?;
        self.put_asset_data(asset, &png)
    }
    pub(crate) fn has_asset(&self, asset: &str) -> bool {
        self.asset_files(asset)[0].exists()
    }
    fn put_asset_data(&self, asset: &str, png: &[u8]) -> Result<()> {
        let [picture, material, texture, built, model] = self.asset_files(asset);
        for file in [&picture, &model] {
            let folder = file.parent().unwrap_or(file);
            fs::create_dir_all(folder).at(folder)?;
        }
        fs::write(&picture, png).at(&picture)?;
        exists_or(&built, |p| fs::remove_file(p))?;
        write(&material, &json!({ "passes": [{
            "blending": "translucent", "combos": {}, "cullmode": "nocull", "depthtest": "disabled",
            "depthwrite": "disabled", "shader": "genericimage4", "textures": [asset],
        }]}))?;
        write(&texture, &json!({
            "bleedtransparentcolors": true, "clampuvs": true, "format": "rgba8888", "nomip": "false",
            "nointerpolation": "false", "nonpoweroftwo": "true",
        }))?;
        write(&model, &json!({ "autosize": true, "material": format!("materials/{asset}.json") }))
    }

    /// A picture for an effect: only the texture, it is not a layer.
    pub(crate) fn put_texture(&self, asset: &str, picture: &DynamicImage) -> Result<()> {
        let [png, _, texture, built, _] = self.asset_files(asset);
        let folder = png.parent().unwrap_or(&png);
        fs::create_dir_all(folder).at(folder)?;
        picture.save(&png).at(&png)?;
        exists_or(&built, |p| fs::remove_file(p))?;
        write(&texture, &json!({
            "clampuvs": true, "format": "rgba8888", "nomip": "true", "nointerpolation": "false", "nonpoweroftwo": "true",
        }))
    }

    /// Copies the pictures of its items into the wallpaper if they are not there yet.
    pub(crate) fn put_items(&self, v: &Version) -> Result<()> {
        for (item, s) in v.layers().filter_map(|i| items::sprite(&i.kind).map(|s| (i, s))) {
            let asset = format!("items/{}", item.kind);
            let there = self.asset_files(&asset).iter().all(|f| f.extension().is_some_and(|e| e == "tex") || f.exists());
            if !there || fs::read(&self.asset_files(&asset)[0]).is_ok_and(|old| old != s.png) {
                self.put_asset_data(&asset, s.png)?;
            }
        }
        Ok(())
    }

    /// Copies the version's pictures into the wallpaper and creates missing layers.
    /// Returns the position it already had.
    pub(crate) fn put_pictures(&self, v: &Version) -> Result<(Wallpaper, Option<Place>)> {
        let mut w = self.load()?;
        let place = w.layer(v).map(|_| w.place_of(v)).transpose()?;
        let cigarette = v.cigarette()?;
        self.put_items(v)?;
        self.put_motion(v)?;
        if place.is_none() {
            w.new_layer(&v.asset(), v.info.size.map(f64::from), false.into(), w.behind_new());
        }
        if let Some([_, _, n]) = cigarette {
            let asset = v.asset() + "_cigarette";
            self.put_asset(&asset, &v.step("5_cigarette-only.png"))?;
            if w.cigarette_layer(v).is_none() {
                let visible = json!({ "script": shown_with("cigarette", v), "value": false });
                let behind = w.layer(v).map_or_else(|| w.behind_new(), |i| i + 1);
                w.new_layer(&asset, [n, n], visible, behind);
            }
        }
        Ok((w, place))
    }

    /// A number that no character has or had: Wallpaper Engine remembers the settings of removed
    /// ones by it.
    pub(crate) fn new_number(&self) -> Result<u64> {
        let removed = subfolders(&self.characters().join("_removed")).unwrap_or_default();
        let removed = removed.iter().filter_map(|(_, f)| read(&f.join("info.json")).ok()?["id"].as_u64());
        Ok(self.versions()?.iter().map(|v| v.info.id).chain(removed).max().unwrap_or(0) + 1)
    }

    /// Stores a finished cutout as a new version and puts it in the wallpaper.
    pub fn add(&self, new: &NewVersion) -> Result<Version> {
        let parts = [new.character, new.pose, new.version].map(slug);
        if parts.iter().any(String::is_empty) {
            return Err(Problem::new("namesMissing", ""));
        }
        let key = parts.join("/");
        let folder = parts.iter().fold(self.characters(), |p, part| p.join(part));
        if folder.exists() {
            return Err(Problem::new("versionExists", new.version));
        }
        let id = self.new_number()?;
        let info = Info {
            id,
            label: new.label.to_owned(),
            character: new.character.to_owned(),
            pose: new.pose.to_owned(),
            version: new.version.to_owned(),
            size: [new.plain.width(), new.plain.height()],
            tip: new.tip,
            items: new.items.clone(),
            no_cigarette: false,
            accessories: Vec::new(),
            source_size: Some(new.source_size),
            crop: Some(new.crop),
            background_limit: new.limit,
            transparent: Some(new.limit.is_none()),
            more: Map::new(),
        };
        let mut v = Version { folder, key, info };
        v.note_cigarette();
        let store = || -> Result<()> {
            fs::create_dir_all(v.step("")).at(&v.folder)?;
            v.save()?;
            cutout::join(new.plain, new.alpha).save(v.picture())?;
            new.plain.save(v.step("4_cropped.png"))?;
            if let Some(enlarged) = new.enlarged {
                fs::copy(enlarged, v.step("3_enlarged-4x.png")).at(enlarged)?;
            }
            let ext = new.source.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            fs::copy(new.source, v.step(&format!("2_ai-result.{ext}"))).at(new.source)?;
            self.follow_pose(&v)?;
            let (mut w, _) = self.put_pictures(&v)?;
            w.place(&v, new.place)?;
            if w.project["preview"].is_null() {
                let [r, g, b] = self.background();
                let mut preview = RgbaImage::from_pixel(SMALL.0, SMALL.1, image::Rgba([r, g, b, 255]));
                image::imageops::overlay(&mut preview, &small(&v, new.place)?, 0, 0);
                DynamicImage::from(preview).into_rgb8().save(self.wallpaper().join("preview.jpg"))?;
                w.project["preview"] = "preview.jpg".into();
            }
            self.save(&mut w)
        };
        if let Err(problem) = store() {
            // The wallpaper files are written last, so only the new files have to go
            self.remove_assets(&v);
            let _ = fs::remove_dir_all(&v.folder);
            tidy(v.folder.parent().unwrap_or(&v.folder), &self.characters());
            return Err(problem);
        }
        Ok(v)
    }

    /// After the pictures or cigarette.json of a version changed: puts them in the wallpaper and
    /// keeps the position.
    pub fn refresh(&self, key: &str) -> Result<()> {
        let v = self.version(key)?;
        self.refresh_motion(&v)?;
        let (mut w, place) = self.put_pictures(&v)?;
        w.place(&v, place.ok_or_else(|| Problem::new("noLayer", &v.info.label))?)?;
        self.save(&mut w)
    }

    /// Replaces the finished picture (same size), the start of the smoke and the items. `limit` is
    /// the new strength if the background was removed again. The files before the change are kept in
    /// `characters/_removed`.
    pub fn edit(
        &self, key: &str, new: Option<&RgbaImage>, tip: Option<[i64; 2]>, items: Vec<Item>, limit: Option<u8>,
    ) -> Result<()> {
        self.replace(key, |v| {
            if let Some(new) = new {
                if let Some(at) = v.cigarette()? {
                    let layers = v.cigarette_pictures();
                    let (mut without, mut only) = (cutout::open(&layers[0])?, cutout::open(&layers[1])?);
                    cutout::follow(&cutout::open(&v.picture())?, new, &mut without, &mut only, at);
                    without.save(&layers[0])?;
                    only.save(&layers[1])?;
                }
                new.save(v.picture())?;
            }
            v.info.tip = tip;
            v.info.items = items;
            v.note_cigarette();
            if limit.is_some() {
                v.info.background_limit = limit;
            }
            Ok(new.is_some())
        })
    }

    /// Changes the start of the smoke and the items. Switching something on or off is not worth
    /// keeping the state before.
    pub fn set_items(&self, key: &str, tip: Option<[i64; 2]>, items: Vec<Item>) -> Result<()> {
        let mut v = self.version(key)?;
        let shown = |all: &[Item]| all.iter().map(|i| Item { on: true, ..i.clone() }).collect::<Vec<_>>();
        if tip != v.info.tip || shown(&items) != shown(&self.items_of(&v)?) {
            return self.edit(key, None, tip, items, None);
        }
        let old = std::mem::replace(&mut v.info.items, items);
        v.save()?;
        let done = self.load().and_then(|mut w| {
            w.switch_items(&v);
            self.save(&mut w)
        });
        if done.is_err() {
            v.info.items = old;
            let _ = v.save();
        }
        done
    }

    /// Gives a version other items, without keeping the state before.
    pub(crate) fn put_others(&self, key: &str, items: Vec<Item>, no_cigarette: bool) -> Result<()> {
        let mut v = self.version(key)?;
        let place = self.place_of(&v)?;
        (v.info.items, v.info.no_cigarette) = (items, no_cigarette);
        v.save()?;
        self.put_items(&v)?;
        let mut w = self.load()?;
        w.place(&v, place)?;
        w.switch_items(&v);
        self.save(&mut w)
    }

    /// `change` writes the pictures and changes the info of a version, and tells whether there is a
    /// new picture. The files before that are kept in `characters/_removed`, and put back if
    /// something fails.
    pub(crate) fn replace(&self, key: &str, change: impl FnOnce(&mut Version) -> Result<bool>) -> Result<()> {
        let mut v = self.version(key)?;
        let place = self.place_of(&v)?;
        let mut files = vec![v.folder.join("info.json"), v.picture()];
        files.extend([v.folder.join("motion.json")].into_iter().filter(|f| f.exists()));
        if v.cigarette()?.is_some() {
            files.extend(v.cigarette_pictures());
        }
        let removed = self.characters().join("_removed");
        let kept = free_folder(&removed, key, BEFORE_EDIT);
        fs::create_dir_all(&kept).at(&kept)?;
        let copy_of = |file: &Path| kept.join(file.file_name().unwrap_or_default());
        for file in &files {
            fs::copy(file, copy_of(file)).at(file)?;
        }
        let store = || -> Result<()> {
            let new = change(&mut v)?;
            v.save()?;
            if new {
                self.refresh_motion(&v)?;
            }
            self.put_items(&v)?;
            let mut w = if new { self.put_pictures(&v)?.0 } else { self.load()? };
            w.place(&v, place)?;
            w.switch_items(&v);
            self.save(&mut w)
        };
        let done = store();
        if done.is_err() {
            for file in &files {
                let _ = fs::copy(copy_of(file), file);
            }
            let _ = self.version(key).and_then(|v| self.put_pictures(&v));
        } else {
            forget_oldest(&removed, true);
        }
        done
    }

    /// Changes the name in the list, the position, or both.
    pub fn change(&self, key: &str, label: Option<&str>, place: Option<Place>) -> Result<()> {
        let mut v = self.version(key)?;
        let mut w = self.load()?;
        if let Some(place) = place {
            w.place(&v, place)?;
        }
        let old = label.map(|label| std::mem::replace(&mut v.info.label, label.to_owned()));
        if old.is_some() {
            v.save()?;
        }
        let done = self.save(&mut w);
        if let (true, Some(old)) = (done.is_err(), old) {
            v.info.label = old;
            let _ = v.save();
        }
        done
    }

    /// Takes a version out of the wallpaper. Its folder is moved to `characters/_removed`.
    pub fn remove(&self, key: &str) -> Result<()> {
        let v = self.version(key)?;
        let versions = self.versions()?;
        if versions.len() < 2 {
            return Err(Problem::new("lastPicture", &v.info.label));
        }
        let mut w = self.load()?;
        let place = w.place_of(&v);
        let was = w.shown_first(&versions, &v);
        w.objects_mut().retain(|o| !Wallpaper::is_item(o, &v));
        let mut layers: Vec<usize> = w.layer(&v).into_iter().chain(w.cigarette_layer(&v)).collect();
        layers.sort_unstable_by(|a, b| b.cmp(a));
        for i in layers {
            w.objects_mut().remove(i);
        }
        w.set_smoke(&v.value(), None);
        let removed = self.characters().join("_removed");
        fs::create_dir_all(&removed).at(&removed)?;
        let to = free_folder(&removed, &v.key, "");
        fs::rename(&v.folder, &to).at(&v.folder)?;
        if let Err(problem) = self.save(&mut w) {
            let _ = fs::rename(&to, &v.folder);
            return Err(problem);
        }
        if let Ok(place) = place {
            // For bringing it back; without it the place is looked up in the backups
            let left: Vec<Version> = versions.into_iter().filter(|other| other.key != v.key).collect();
            let first = Instead { character: was[0].then(|| w.shown_for(&left, &v)).flatten(), start: was[1].then(|| w.shown_at_start(&left)).flatten() };
            let _ = write(&to.join(PLACE), &Stood { place, first });
        }
        tidy(v.folder.parent().unwrap_or(&v.folder), &self.characters());
        forget_oldest(&removed, false);
        // It is gone from the wallpaper. A file that is still open somewhere only takes up space
        self.remove_assets(&v);
        Ok(())
    }

    /// Everything of a version in the folder of the wallpaper.
    pub(crate) fn remove_assets(&self, v: &Version) {
        let _ = self.remove_accessories(&v.asset());
        for part in ["", "_cigarette"].into_iter().chain(motion::MASKS) {
            let _ = self.remove_asset(&(v.asset() + part));
        }
    }

    /// Position for a new version of an existing pose, so the body does not jump when switching.
    /// `None` if there is no such pose or the pictures do not match.
    pub fn same_spot(
        &self, character: &str, pose: &str, source: [u32; 2], crop: [i64; 4], factor: f64, size: [u32; 2],
    ) -> Result<Option<Place>> {
        let prefix = format!("{}/{}/", slug(character), slug(pose));
        let w = self.load()?;
        for v in self.versions()?.iter().filter(|v| v.key.starts_with(&prefix)) {
            let Some(way) = Alignment::new(&v.info, source, crop, factor) else { continue };
            let Ok(old) = w.place_of(v) else { continue };
            // The middle of the new picture on the old one
            let at = way.back(size.map(|n| f64::from(n) / 2.0));
            let middle = v.info.size.map(|n| f64::from(n) / 2.0);
            return Ok(Some(Place {
                x: old.x + (at[0] - middle[0]) * old.scale,
                y: old.y - (at[1] - middle[1]) * old.scale,
                scale: old.scale / way.scale,
            }));
        }
        Ok(None)
    }
}

pub fn is_picture(path: &Path) -> bool {
    path.extension().is_some_and(|e| PICTURES.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_names() {
        assert_eq!(slug("Sitting (can raised)"), "sitting-can-raised");
        assert_eq!(slug("  İstanbul Çılgın ŞÖĞÜ! "), "istanbul-cilgin-sogu");
        assert_eq!(slug("???"), "");
        // Other alphabets; names.ts has to come to the same results
        assert_eq!(slug("レイ"), "2b83c4e4");
        assert_eq!(slug("Rei レイ 2"), "rei-2-a944e506");
        assert_ne!(slug("レイ 2"), slug("アスカ 2"));
        assert_eq!([slug("José"), slug("Ева")], ["jos", "f3acb8b8"]);
        // Reserved by Windows
        assert_eq!([slug("CON"), slug("com1"), slug("Com10"), slug("console")], ["con-x", "com1-x", "com10", "console"]);
    }

    #[test]
    fn only_the_newest_removed_characters_stay() {
        let folder = tempfile::tempdir().unwrap();
        let make = |name: String| fs::create_dir(folder.path().join(name)).unwrap();
        // The names are in another order than the times
        for n in 0..REMOVED + 2 {
            let (time, key) = (format!("2026-01-{:02}_10-00-00", n % 28 + 1), format!("k{:02}", 99 - n));
            let time = if n < 28 { time } else { time.replace("-01-", "-02-") };
            make(format!("{key} {time}"));
            make(format!("{key} {time}{BEFORE_EDIT}"));
        }
        make("my own folder".into());
        let exists = |name: &str| folder.path().join(name).exists();
        let count = || subfolders(folder.path()).unwrap().len();

        forget_oldest(folder.path(), true);
        assert_eq!(count(), 2 * REMOVED + 3);
        assert!(!exists("k99 2026-01-01_10-00-00 before-edit") && !exists("k98 2026-01-02_10-00-00 before-edit"));
        assert!(exists("k99 2026-01-01_10-00-00") && exists("k97 2026-01-03_10-00-00 before-edit"));
        forget_oldest(folder.path(), false);
        assert_eq!(count(), 2 * REMOVED + 1);
        assert!(!exists("k99 2026-01-01_10-00-00") && exists("k97 2026-01-03_10-00-00") && exists("my own folder"));
        forget_oldest(&folder.path().join("missing"), true);
    }

    #[test]
    fn names_in_the_list() {
        assert_eq!(auto_label("Alice", "Sitting", "Original"), "Alice: Sitting");
        assert_eq!(auto_label("Alice", "Sitting", "Red dress"), "Alice: Sitting, red dress");
    }

    /// Two characters, one with a cigarette: their settings in Wallpaper Engine, and what is left
    /// after changing and removing them.
    #[test]
    fn characters_can_be_adjusted_in_wallpaper_engine() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::Empty, None).unwrap();
        let p = Project::open(&root).unwrap();
        let source = top.path().join("picture.png");
        RgbaImage::from_pixel(100, 200, image::Rgba([200, 100, 50, 255])).save(&source).unwrap();
        let (plain, alpha) = (RgbImage::new(100, 200), GrayImage::from_pixel(100, 200, image::Luma([255])));
        let place = Place { x: 900.0, y: 500.0, scale: 2.0 };
        let cigarette = Item {
            kind: items::CIGARETTE.into(), x: 50.0, y: 40.0, length: 30.0, angle: 90.0, thickness: 1.0, on: true,
        };
        let add = |character: &str, items: Vec<Item>| {
            p.add(&NewVersion {
                character, pose: "Standing", version: "Original", label: character, source: &source,
                source_size: [100, 200], enlarged: Some(&source), plain: &plain, alpha: &alpha,
                crop: [0, 0, 100, 200], tip: None, items, limit: None, place,
            })
            .unwrap()
        };
        let (alice, bob) = (add("Alice", vec![cigarette.clone()]), add("Bob", Vec::new()));

        let layers = |w: &Wallpaper| -> Vec<String> {
            w.objects().iter().map(|o| o["name"].as_str().unwrap().to_owned()).collect()
        };
        // Bob has none, so there is nothing to switch on. Those of older versions of this program have one
        let w = p.load().unwrap();
        assert_eq!(layers(&w), ["Characters", "alice/standing_original", "alice/standing_original_cigarette", "bob/standing_original"]);
        assert!(w.project["general"]["properties"]["cigaretteshow2"].is_null());
        assert_eq!(
            w.project["general"]["properties"]["cigarette"]["condition"],
            "!removecharacter.value && false",
        );
        let from_older = |key: &str| {
            let mut v = p.version(key).unwrap();
            v.info.no_cigarette = false;
            v.save().unwrap();
            p.change(key, Some(&v.info.label), None).unwrap();
        };
        from_older(&bob.key);
        let w = p.load().unwrap();
        assert_eq!(layers(&w), ["Characters", "alice/standing_original", "alice/standing_original_cigarette", "bob/standing_original", "bob/standing_original_cigarette"]);
        let group = &w.objects()[0];
        assert!(w.objects()[1..].iter().all(|o| o["parent"] == group["id"]));
        // The top of both pictures: 500 + 100 * 2, and their size on the screen
        let tops = r#"{"1": [900.00, 700.00, 200.00, 400.00], "2": [900.00, 700.00, 200.00, 400.00]}"#;
        assert!(group["origin"]["script"].as_str().unwrap().contains(tops));
        // From the mouth (900, 620) straight down
        let item = &w.objects()[2];
        assert_eq!(item["origin"]["value"], "900.00000 590.00000 0.00000");
        assert_eq!(item["angles"]["value"], "0.00000 0.00000 -1.57080");
        let script = item["origin"]["script"].as_str().unwrap();
        assert!(script.contains("START = [900.000, 620.000], MIDDLE = [30.000, "), "{script}");
        assert!(script.contains("WAY = [100.00, 100.00, 320.00, 80.00]"), "{script}");
        assert!(p.wallpaper().join("materials/items/cigarette.png").exists());

        // Alice's is on at first, the one of Bob is off
        let setting = |w: &Wallpaper, name: &str| w.project["general"]["properties"][name].clone();
        let shown = |w: &Wallpaper, layer: usize| w.objects()[layer]["visible"]["script"].as_str().unwrap().to_owned();
        assert!(shown(&w, 2).contains("SETTING = 'cigaretteshow1'") && shown(&w, 4).contains("SETTING = 'cigaretteshow2'"));
        assert!(setting(&w, "cigaretteshow1")["value"] == true && setting(&w, "cigaretteshow2")["value"] == false);
        assert_eq!(
            setting(&w, "cigarette")["condition"],
            "!removecharacter.value && false",
        );
        assert_eq!(setting(&w, "cigaretteposx1")["condition"], "!removecharacter.value && charactername.value == 'alice' && cigaretteshow1.value");
        assert_eq!(setting(&w, "cigaretteposx2")["condition"], "!removecharacter.value && charactername.value == 'bob' && cigaretteshow2.value");

        // The categories "Background" and "Character", and every setting has a number of its own
        let sorted = |w: &Wallpaper| -> Vec<String> {
            let all = w.project["general"]["properties"].as_object().unwrap();
            let mut all: Vec<_> = all.iter().map(|(name, p)| (order(p), name.clone())).collect();
            all.sort();
            all.into_iter().map(|(n, name)| format!("{n} {name}")).collect()
        };
        let both = [
            "98 groupbackground", "99 backgroundcolor", "100 groupcharacter", "101 removecharacter",
            "102 characterchange", "103 characterchangerandom", "104 characterchange1", "105 characterchange2",
            "106 charactername", "107 version_alice", "107 version_bob", "108 pose_alice__original",
            "108 pose_bob__original", "109 characterposx1", "109 characterposx2", "110 characterposy1",
            "110 characterposy2", "111 charactersize1", "111 charactersize2", "112 headingaccessories",
            "113 cigarette", "113 cigaretteshow1", "113 cigaretteshow2", "114 cigaretteposx1", "114 cigaretteposx2",
            "115 cigaretteposy1", "115 cigaretteposy2", "116 cigarettesize1", "116 cigarettesize2",
            "117 cigaretteangle1", "117 cigaretteangle2",
        ];
        assert_eq!(sorted(&w), both);
        let id = item["id"].clone();
        p.change(&alice.key, None, Some(Place { x: 800.0, ..place })).unwrap();
        let w = p.load().unwrap();
        assert_eq!(sorted(&w), both);
        assert_eq!((&w.objects()[2]["id"], &w.objects()[2]["origin"]["value"]), (&id, &json!("800.00000 590.00000 0.00000")));

        // The picture on the screen has the cigarette, the picture in the folder does not
        assert_ne!(alice_pixel(&p, &alice.key), alice_pixel(&p, &bob.key));
        // Off at first: still there, nothing else changes, and no older state is kept for that
        let kept = || subfolders(&p.characters().join("_removed")).unwrap_or_default().len();
        let before = kept();
        p.set_items(&alice.key, None, vec![Item { on: false, ..cigarette.clone() }]).unwrap();
        let w = p.load().unwrap();
        assert_eq!((setting(&w, "cigaretteshow1")["value"].clone(), sorted(&w), kept()), (json!(false), both.map(String::from).to_vec(), before));
        assert_eq!(alice_pixel(&p, &alice.key), alice_pixel(&p, &bob.key));
        // Bob's spare one becomes one like the others, and what the editor of Wallpaper Engine changed counts
        let mut spare = p.items_of(&p.version(&bob.key).unwrap()).unwrap();
        assert!(spare.len() == 1 && !spare[0].on);
        spare[0].on = true;
        p.set_items(&bob.key, None, spare.clone()).unwrap();
        assert!(kept() == before && p.items_of(&p.version(&bob.key).unwrap()).unwrap() == spare);
        let mut w = p.load().unwrap();
        w.project["general"]["properties"]["cigaretteshow2"]["value"] = false.into();
        write(&p.settings(), &w.project).unwrap();
        assert!(!p.items_of(&p.version(&bob.key).unwrap()).unwrap()[0].on);
        // None at all
        p.set_items(&alice.key, None, Vec::new()).unwrap();
        let w = p.load().unwrap();
        assert!(kept() == before + 1 && layers(&w).len() == 4 && setting(&w, "cigaretteshow1").is_null());
        assert!(setting(&w, "cigaretteposx1").is_null());
        // Alice's cigarette is part of the picture now: that has the shared switch, and no smoke without it
        p.edit(&alice.key, None, Some([50, 40]), Vec::new(), None).unwrap();
        let mut w = p.load().unwrap();
        let smoke = json!({ "index": 0, "order": 118, "text": "Cigarette smoke", "type": "bool", "value": true });
        w.project["general"]["properties"]["cigarettesmoke"] = smoke;
        write(&p.settings(), &w.project).unwrap();
        p.edit(&bob.key, None, None, vec![cigarette.clone()], None).unwrap();
        let w = p.load().unwrap();
        assert_eq!(layers(&w).len(), 4);
        assert!(setting(&w, "cigaretteshow1").is_null() && shown(&w, 3).contains("SETTING = 'cigaretteshow2'"));
        assert_eq!(setting(&w, "cigarette")["condition"], "!removecharacter.value && charactername.value == 'alice'");
        assert_eq!(
            setting(&w, "cigarettesmoke")["condition"],
            "!removecharacter.value && charactername.value == 'alice' && cigarette.value",
        );
        let smoke = setting(&w, "cigarettesmoke2");
        assert_eq!(smoke["condition"], "!removecharacter.value && charactername.value == 'bob' && cigaretteshow2.value");
        assert!(smoke["value"] == true && smoke["order"] == setting(&w, "cigarettesmoke")["order"]);
        // How strong it is: right below, and what was chosen stays
        let opacity = setting(&w, "cigarettesmokeopacity2");
        assert_eq!(
            opacity["condition"],
            "!removecharacter.value && charactername.value == 'bob' && cigaretteshow2.value && cigarettesmoke2.value",
        );
        assert!(opacity["value"] == SMOKE_OPACITY && order(&opacity) == order(&smoke) + 1);
        assert_eq!(
            setting(&w, "cigarettesmokeopacity1")["condition"],
            "!removecharacter.value && charactername.value == 'alice' && cigarette.value && cigarettesmoke.value",
        );
        p.set_smoke_opacity(&bob.key, 0.35).unwrap();
        p.edit(&bob.key, None, None, vec![Item { x: 45.0, ..cigarette.clone() }], None).unwrap();
        assert_eq!(p.smoke_opacity(&p.version(&bob.key).unwrap()).unwrap(), 0.35);
        assert_eq!(p.smoke_opacity(&p.version(&alice.key).unwrap()).unwrap(), SMOKE_OPACITY);
        p.remove(&alice.key).unwrap();
        let mut w = p.load().unwrap();
        assert_eq!(layers(&w), ["Characters", "bob/standing_original", "bob/standing_original_cigarette"]);
        assert!(sorted(&w).iter().all(|name| !name.ends_with("x1")));

        // A wallpaper of an older version gets the cigarette with the next change
        p.edit(&bob.key, None, None, Vec::new(), None).unwrap();
        assert_eq!(layers(&p.load().unwrap()).len(), 2);
        from_older(&bob.key);
        w = p.load().unwrap();
        w.objects_mut().retain(|o| !Wallpaper::is_item(o, &bob));
        write(&p.scene(), &w.scene).unwrap();
        p.change(&bob.key, Some("Bobby"), None).unwrap();
        assert_eq!(layers(&p.load().unwrap()).len(), 3);
    }
    /// With many characters Wallpaper Engine must still read every condition, and the smoke moves with them.
    #[test]
    fn every_cigarette_has_its_own_smoke_setting() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::CharacterStage, None).unwrap();
        let p = Project::open(&root).unwrap();
        // As before version 2.1.1
        let particle = p.wallpaper().join("particles/cigarette_smoke.json");
        let new = read(&particle).unwrap();
        assert_eq!(new["flags"], 0);
        let mut old = new.clone();
        old["flags"] = 1.into();
        for (at, values) in [(0, [1.3, 1.3]), (1, [45.0, 85.0])] {
            old["initializer"][at]["min"] = values[0].into();
            old["initializer"][at]["max"] = values[1].into();
        }
        write(&particle, &old).unwrap();

        let source = top.path().join("picture.png");
        RgbImage::new(10, 20).save(&source).unwrap();
        let (plain, alpha) = (RgbImage::new(10, 20), GrayImage::from_pixel(10, 20, image::Luma([255])));
        let cigarette = Item { kind: items::CIGARETTE.into(), x: 5.0, y: 4.0, length: 3.0, angle: 0.0, thickness: 1.0, on: false };
        for n in 1..=25 {
            let character = format!("A character with a long name {n}");
            p.add(&NewVersion {
                character: &character, pose: "Standing", version: "Original", label: &character, source: &source,
                source_size: [10, 20], enlarged: None, plain: &plain, alpha: &alpha, crop: [0, 0, 10, 20],
                tip: None, items: vec![cigarette.clone()], limit: None, place: Place { x: 900.0, y: 500.0, scale: 2.0 },
            })
            .unwrap();
        }
        assert_eq!(read(&particle).unwrap(), new);
        // What was changed in the editor stays the same size on the screen
        old["initializer"][1]["max"] = 103.into();
        write(&particle, &old).unwrap();
        let mut w = p.load().unwrap();
        p.save(&mut w).unwrap();
        let changed = read(&particle).unwrap();
        assert_eq!((&changed["flags"], &changed["initializer"][1]["max"]), (&json!(0), &json!(250)));
        assert_eq!(changed["initializer"][0], old["initializer"][0]);
        let settings = w.project["general"]["properties"].as_object().unwrap();
        for (name, setting) in settings {
            let condition = setting["condition"].as_str().unwrap_or("");
            assert!(condition.len() < 1000 && condition.matches(".value").count() < 20, "{name}: {condition}");
        }
        assert_eq!(settings.keys().filter(|name| number_after(SMOKE, name).is_some()).count(), 25);
        // From the tip of the cigarette, and its mouth
        let (at, positions, _) = w.smoke().unwrap();
        assert_eq!(positions["1"].as_array().unwrap()[..4], [json!(906.0), json!(512.0), json!(900.0), json!(512.0)]);
        assert_eq!(w.objects()[at]["visible"], true);
    }
    /// A file that is in use must not leave half of a change behind, and a number is never used again.
    #[test]
    fn nothing_changes_when_a_file_is_locked() {
        use std::os::windows::fs::OpenOptionsExt;
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::Empty, None).unwrap();
        let p = Project::open(&root).unwrap();
        let source = top.path().join("picture.png");
        RgbaImage::from_pixel(10, 20, image::Rgba([200, 100, 50, 255])).save(&source).unwrap();
        let (plain, alpha) = (RgbImage::new(10, 20), GrayImage::from_pixel(10, 20, image::Luma([255])));
        let place = Place { x: 900.0, y: 500.0, scale: 2.0 };
        let add = |character: &str| p.add(&NewVersion {
            character, pose: "Standing", version: "Original", label: character, source: &source,
            source_size: [10, 20], enlarged: Some(&source), plain: &plain, alpha: &alpha,
            crop: [0, 0, 10, 20], tip: None, items: Vec::new(), limit: None, place,
        });
        let (alice, bob) = (add("Alice").unwrap(), add("Bob").unwrap());
        let files = || {
            let mut all = Vec::new();
            for folder in ["wallpaper", "characters"] {
                let mut todo = vec![root.join(folder)];
                while let Some(next) = todo.pop() {
                    for entry in fs::read_dir(next).unwrap() {
                        let path = entry.unwrap().path();
                        if path.is_dir() { todo.push(path) } else { all.push((path.clone(), fs::read(path).unwrap())) }
                    }
                }
            }
            all.sort();
            all
        };
        let before = files();
        {
            // Can be read, but not replaced
            let _open = fs::OpenOptions::new().read(true).share_mode(1).open(p.settings()).unwrap();
            assert_eq!(add("Carol").unwrap_err().code, "file");
            assert_eq!(p.change(&alice.key, Some("Alicia"), Some(Place { x: 1.0, ..place })).unwrap_err().code, "file");
            assert_eq!(p.remove(&bob.key).unwrap_err().code, "file");
            let red = RgbaImage::from_pixel(10, 20, image::Rgba([255, 0, 0, 255]));
            assert_eq!(p.edit(&alice.key, Some(&red), None, Vec::new(), None).unwrap_err().code, "file");
        }
        let after = files().into_iter().filter(|(path, _)| !path.to_string_lossy().contains("_removed")).collect::<Vec<_>>();
        let names = |all: &[(PathBuf, Vec<u8>)]| all.iter().map(|(path, _)| path.clone()).collect::<Vec<_>>();
        assert_eq!(names(&after), names(&before));
        for (old, new) in before.iter().zip(&after) {
            assert!(old.1 == new.1, "{} changed", old.0.display());
        }

        // The built picture is open in Wallpaper Engine: the character is removed anyway
        let built = p.wallpaper().join("materials/characters/bob/standing_original.tex");
        fs::write(&built, "x").unwrap();
        let open = fs::OpenOptions::new().read(true).share_mode(1).open(&built).unwrap();
        p.remove(&bob.key).unwrap();
        drop(open);
        assert_eq!(p.versions().unwrap().len(), 1);
        assert_eq!((alice.info.id, bob.info.id, add("Bob").unwrap().info.id), (1, 2, 3));
    }
    fn alice_pixel(p: &Project, key: &str) -> image::Rgba<u8> {
        *p.version(key).unwrap().complete().unwrap().get_pixel(50, 55)
    }

    /// Files must come out exactly as they went in, otherwise every change would rewrite unrelated
    /// lines. The style is the one of the Wallpaper Engine editor. WALLPAPER_PROJECT also checks a
    /// real project.
    #[test]
    fn wallpaper_files_survive_a_round_trip() {
        let check = |before: &str| {
            let data: Value = serde_json::from_str(before).unwrap();
            assert_eq!(String::from_utf8(to_text(&data).unwrap()).unwrap(), before);
        };
        check(include_str!("sample_scene.json").replace("\r\n", "\n").as_str());
        if let Some(root) = std::env::var_os("WALLPAPER_PROJECT") {
            for file in ["scene.json", "project.json"] {
                let text = fs::read_to_string(Path::new(&root).join("wallpaper").join(file)).unwrap();
                check(&text.replace("\r\n", "\n"));
            }
        }
    }
}
