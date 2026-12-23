//! The wallpaper project: finds, adds, moves, renames and removes character versions.
//!
//! Every change reads the current scene.json / project.json first and only touches the parts that
//! belong to that version, so changes made in the Wallpaper Engine editor stay. Both files are
//! copied to `backups/` before they are written.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use image::{DynamicImage, GrayImage, RgbImage, RgbaImage};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::cutout;
use crate::problem::{At, Problem, Result};

const PROP: &str = "character";
const SMOKE_ID: u64 = 140;
/// Cigarette tip that belongs to the smoke layer's own origin; other tips are moved relative to it.
const TIP_TO_SMOKE: (f64, f64) = (998.96, 827.74);
/// Smoke position for versions without a cigarette.
const HIDDEN: i64 = -5000;
const BACKUPS: usize = 30;
const SMOKE_JS: &str = include_str!("scripts/smoke_position.js");
const CIGARETTE_JS: &str = include_str!("scripts/cigarette_visible.js");
const EMPTY_SCENE: &str = include_str!("templates/scene.json");
const EMPTY_PROJECT: &str = include_str!("templates/project.json");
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
    pub tip: Option<[i64; 2]>,
    #[serde(default)]
    pub source_size: Option<[u32; 2]>,
    #[serde(default)]
    pub crop: Option<[i64; 4]>,
    #[serde(default)]
    pub background_limit: Option<u8>,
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
    fn load(folder: PathBuf, key: String) -> Result<Self> {
        let path = folder.join("info.json");
        let info = serde_json::from_value(read(&path)?).at(&path)?;
        Ok(Self { folder, key, info })
    }
    fn value(&self) -> String {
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
    fn asset(&self) -> String {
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
    fn save(&self) -> Result<()> {
        write(&self.folder.join("info.json"), &self.info)
    }
}

fn asset_name(key: &str) -> String {
    let (character, rest) = key.split_once('/').unwrap_or((key, ""));
    format!("characters/{character}/{}", rest.replace('/', "_"))
}

/// A place as part of a file name, such as `left120_y540_zoom45.2`: how far the middle of the
/// character (`center` pixels right of the middle of its picture) is from the middle of the screen.
fn place_name(place: Place, center: f64) -> String {
    let off = (place.x + center * place.scale - cutout::SCREEN.0 / 2.0).round() as i64;
    let side = match off {
        0 => "middle".to_owned(),
        1.. => format!("right{off}"),
        _ => format!("left{}", -off),
    };
    format!("{side}_y{}_zoom{:.1}", place.y.round() as i64, place.scale * 100.0)
}

/// Folder name for a typed name: small letters, digits and "-".
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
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
    out.trim_end_matches('-').to_owned()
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
fn write(path: &Path, data: &impl Serialize) -> Result<()> {
    let mut new = path.as_os_str().to_owned();
    new.push(".new");
    let new = PathBuf::from(new);
    fs::write(&new, to_text(data)?).at(&new)?;
    fs::rename(&new, path).at(path)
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
fn tidy(mut folder: &Path, stop: &Path) {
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
    pub enlarged: &'a Path,
    pub plain: &'a RgbImage,
    pub alpha: &'a GrayImage,
    pub crop: [i64; 4],
    pub factor: f64,
    /// Cigarette tip in pixels of the original picture.
    pub tip: Option<[f64; 2]>,
    pub limit: Option<u8>,
    pub place: Place,
}

fn put(layer: &mut Value, (x, y): (f64, f64), scale: f64) {
    layer["origin"] = format!("{x:.5} {y:.5} 0.00000").into();
    layer["scale"] = format!("{scale:.5} {scale:.5} {scale:.5}").into();
}

/// The layer of a picture or its cigarette.
fn is_character(layer: &Value) -> bool {
    layer["visible"]["user"]["name"] == PROP
        || layer["image"].as_str().is_some_and(|i| i.starts_with("models/characters/"))
}

/// The smoke layer: its index, its positions per "Character" value and its own origin.
type Smoke = (usize, Map<String, Value>, (f64, f64));

/// scene.json and project.json, loaded fresh for every change.
struct Wallpaper {
    scene: Value,
    project: Value,
}

impl Wallpaper {
    fn objects(&self) -> &Vec<Value> {
        self.scene["objects"].as_array().expect("checked when loading")
    }
    fn objects_mut(&mut self) -> &mut Vec<Value> {
        self.scene["objects"].as_array_mut().expect("checked when loading")
    }
    fn options(&self) -> &Vec<Value> {
        self.project["general"]["properties"][PROP]["options"].as_array().expect("checked when loading")
    }

    /// The picture's layer, found through its "Character" value, so renaming it in the editor does
    /// no harm.
    fn layer(&self, v: &Version) -> Option<usize> {
        self.objects().iter().position(|o| {
            let user = &o["visible"]["user"];
            let condition = &user["condition"];
            user["name"] == PROP && (condition == &v.value() || condition.as_u64() == Some(v.info.id))
        })
    }
    fn cigarette_layer(&self, v: &Version) -> Option<usize> {
        let model = format!("models/{}_cigarette.json", v.asset());
        self.objects().iter().position(|o| o["image"] == model.as_str())
    }
    fn place_of(&self, v: &Version) -> Result<Place> {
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
        let mut entries: Vec<_> = all.into_iter().collect();
        entries.sort_by_key(|(k, _)| k.parse::<u64>().unwrap_or(u64::MAX));
        let list: Vec<String> = entries.iter().map(|(k, p)| format!("\"{k}\": [{}, {}]", p[0], p[1])).collect();
        self.objects_mut()[i]["origin"]["script"] = SMOKE_JS.replace("%s", &format!("{{{}}}", list.join(", "))).into();
    }

    /// Moves the picture, its cigarette and its smoke.
    fn place(&mut self, v: &Version, p: Place) -> Result<()> {
        let layer = self.layer(v).ok_or_else(|| Problem::new("noLayer", &v.info.label))?;
        let [w, h] = v.info.size.map(f64::from);
        let at = |x: f64, y: f64| (p.x + (x - w / 2.0) * p.scale, p.y - (y - h / 2.0) * p.scale);
        put(&mut self.objects_mut()[layer], (p.x, p.y), p.scale);
        if let (Some(i), Some([x, y, n])) = (self.cigarette_layer(v), v.cigarette()?) {
            put(&mut self.objects_mut()[i], at(x + n / 2.0, y + n / 2.0), p.scale);
        }
        let smoke = match (v.info.tip, self.smoke()) {
            (Some([x, y]), Some((_, _, base))) => {
                let (x, y) = at(x as f64, y as f64);
                let short = |n: f64| format!("{n:.2}").parse::<f64>().unwrap_or(n);
                json!([short(x + base.0 - TIP_TO_SMOKE.0), short(y + base.1 - TIP_TO_SMOKE.1)])
            }
            _ => json!([0, HIDDEN]),
        };
        self.set_smoke(&v.value(), Some(smoke));
        Ok(())
    }

    /// Adds an image layer in front of the first `behind` layers.
    fn new_layer(&mut self, asset: &str, size: [f64; 2], visible: Value, behind: usize) {
        let id = self.objects().iter().filter_map(|o| o["id"].as_u64()).max().unwrap_or(0) + 1;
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
        last.map_or_else(|| self.objects().iter().take_while(|o| o["image"].is_string()).count(), |i| i + 1)
    }

    /// Takes out everything that belongs to characters.
    fn clear(&mut self) {
        self.objects_mut().retain(|o| !is_character(o));
        for value in self.smoke().into_iter().flat_map(|(_, all, _)| all.into_iter().map(|(k, _)| k)) {
            self.set_smoke(&value, None);
        }
        // No smoke while there is no character
        self.set_smoke("", Some(json!([0, HIDDEN])));
        let prop = &mut self.project["general"]["properties"][PROP];
        prop["options"] = json!([]);
        prop["value"] = "".into();
    }

    /// Refreshes the "Character" list: names from info.json, sorted by character and pose.
    /// Unknown entries stay at the end.
    fn list(&mut self, versions: &[Version]) {
        let mut options: Vec<Value> =
            versions.iter().map(|v| json!({ "label": v.info.label, "value": v.value() })).collect();
        let known: HashSet<String> = versions.iter().map(Version::value).collect();
        options.extend(self.options().iter().filter(|o| !known.contains(o["value"].as_str().unwrap_or(""))).cloned());
        let prop = &mut self.project["general"]["properties"][PROP];
        if !options.iter().any(|o| o["value"] == prop["value"]) && !options.is_empty() {
            prop["value"] = options[0]["value"].clone();
        }
        prop["options"] = options.into();
    }
}

fn small(v: &Version, place: Place) -> Result<RgbaImage> {
    let k = f64::from(SMALL.0) / 1920.0;
    let picture = DynamicImage::from(cutout::open(&v.picture())?);
    let [w, h] = v.info.size.map(|n| (f64::from(n) * place.scale * k).round().max(1.0));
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
    pub(crate) fn create(root: &Path, title: &str, from: Option<&Project>) -> Result<()> {
        let p = Self { root: root.to_owned() };
        for folder in [p.characters(), p.inbox(), p.wallpaper()] {
            fs::create_dir_all(&folder).at(&folder)?;
        }
        let mut w = match from {
            Some(from) => {
                let preview = read(&from.settings())?["preview"].as_str().map(PathBuf::from);
                let characters = ["materials", "models"].map(|f| Path::new(f).join("characters"));
                let keep = |path: &Path| !characters.iter().chain(&preview).any(|p| p == path);
                copy_folder(&from.wallpaper(), &p.wallpaper(), &keep)?;
                from.load()?
            }
            None => Wallpaper { scene: serde_json::from_str(EMPTY_SCENE)?, project: serde_json::from_str(EMPTY_PROJECT)? },
        };
        w.clear();
        w.project["title"] = title.into();
        if let Some(settings) = w.project.as_object_mut() {
            // A copy is not the published wallpaper, and it gets its own preview
            for key in ["preview", "workshopid", "workshopurl"] {
                settings.shift_remove(key);
            }
        }
        write(&p.scene(), &w.scene)?;
        write(&p.settings(), &w.project)
    }
    /// Name of the wallpaper in Wallpaper Engine.
    pub fn title(&self) -> String {
        let title = || Some(read(&self.settings()).ok()?["title"].as_str()?.to_owned());
        title().unwrap_or_else(|| self.root.file_name().unwrap_or_default().to_string_lossy().into_owned())
    }
    /// What the scene has besides characters: a smoke layer, and "clock" and "media".
    pub fn extras(&self) -> Result<(bool, Vec<&'static str>)> {
        let w = self.load()?;
        let properties = &w.project["general"]["properties"];
        let shown = [("clock", "datetime"), ("media", "mediadisplay")];
        let shown = shown.into_iter().filter(|(_, p)| properties[p].is_object()).map(|(name, _)| name).collect();
        Ok((w.smoke().is_some(), shown))
    }
    /// Small picture of the screen with the character that is chosen at first, without background.
    pub fn small(&self) -> Result<RgbaImage> {
        let w = self.load()?;
        let versions = self.versions()?;
        let chosen = &w.project["general"]["properties"][PROP]["value"];
        let v = versions.iter().find(|v| *chosen == v.value()).or(versions.first());
        let v = v.ok_or_else(|| Problem::new("noPicture", ""))?;
        small(v, w.place_of(v)?)
    }
    /// Saves the screen as a picture for the Windows desktop: one character on a plain color, no
    /// clock or other things. Only exactly the same choice replaces its old picture.
    pub fn save_photo(&self, key: &str, place: Place, color: [u8; 3], width: u32) -> Result<PathBuf> {
        let v = self.version(key)?;
        let width = width.clamp(640, 7680);
        let picture = cutout::open(&v.picture())?;
        let photo = cutout::photo(&picture, place, color, width);
        let center = cutout::mass_center(&cutout::alpha(&picture)) - f64::from(picture.width()) / 2.0;
        let folder = self.root.join("photos");
        fs::create_dir_all(&folder).at(&folder)?;
        let [r, g, b] = color;
        let name = format!(
            "{}_{r:02x}{g:02x}{b:02x}_{}_{width}x{}.png",
            key.replace('/', "_"), place_name(place, center), photo.height(),
        );
        let path = folder.join(name);
        photo.save(&path)?;
        Ok(path)
    }
    pub fn inbox(&self) -> PathBuf {
        self.root.join("inbox")
    }
    fn characters(&self) -> PathBuf {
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

    fn load(&self) -> Result<Wallpaper> {
        let w = Wallpaper { scene: read(&self.scene())?, project: read(&self.settings())? };
        let good = w.scene["objects"].is_array()
            && w.project["general"]["properties"][PROP]["options"].is_array();
        if good { Ok(w) } else { Err(Problem::new("notThisWallpaper", self.wallpaper().display())) }
    }
    fn save(&self, w: &Wallpaper) -> Result<()> {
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
        write(&self.scene(), &w.scene)?;
        write(&self.settings(), &w.project)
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
    pub fn place_of(&self, v: &Version) -> Result<Place> {
        self.load()?.place_of(v)
    }

    /// Picture, material, texture settings, built texture and model of an asset.
    fn asset_files(&self, asset: &str) -> [PathBuf; 5] {
        [("materials", "png"), ("materials", "json"), ("materials", "tex-json"), ("materials", "tex"), ("models", "json")]
            .map(|(folder, ext)| self.wallpaper().join(folder).join(format!("{asset}.{ext}")))
    }
    fn remove_asset(&self, asset: &str) -> Result<()> {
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
    fn put_asset(&self, asset: &str, png: &Path) -> Result<()> {
        let [picture, material, texture, built, model] = self.asset_files(asset);
        for file in [&picture, &model] {
            let folder = file.parent().unwrap_or(file);
            fs::create_dir_all(folder).at(folder)?;
        }
        fs::copy(png, &picture).at(png)?;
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

    /// Copies the version's pictures into the wallpaper and creates missing layers.
    /// Returns the position it already had.
    fn put_pictures(&self, v: &Version) -> Result<(Wallpaper, Option<Place>)> {
        let mut w = self.load()?;
        let place = w.layer(v).map(|_| w.place_of(v)).transpose()?;
        let cigarette = v.cigarette()?;
        let picture = if cigarette.is_some() { v.step("5_no-cigarette.png") } else { v.picture() };
        self.put_asset(&v.asset(), &picture)?;
        if place.is_none() {
            let visible = json!({ "user": { "condition": v.value(), "name": PROP }, "value": false });
            w.new_layer(&v.asset(), v.info.size.map(f64::from), visible, w.behind_new());
        }
        if let Some([_, _, n]) = cigarette {
            let asset = v.asset() + "_cigarette";
            self.put_asset(&asset, &v.step("5_cigarette-only.png"))?;
            if w.cigarette_layer(v).is_none() {
                let visible = json!({ "script": CIGARETTE_JS.replace("%s", &v.value()), "value": false });
                let behind = w.layer(v).map_or_else(|| w.behind_new(), |i| i + 1);
                w.new_layer(&asset, [n, n], visible, behind);
            }
        }
        Ok((w, place))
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
        let w = self.load()?;
        let listed = w.options().iter().filter_map(|o| o["value"].as_str()?.parse().ok());
        let id = self.versions()?.iter().map(|v| v.info.id).chain(listed).max().unwrap_or(0) + 1;
        let [x0, y0, ..] = new.crop;
        let tip = new.tip.map(|[x, y]| {
            [(x - x0 as f64) * new.factor, (y - y0 as f64) * new.factor].map(|n| n.round_ties_even() as i64)
        });
        let info = Info {
            id,
            label: new.label.to_owned(),
            character: new.character.to_owned(),
            pose: new.pose.to_owned(),
            version: new.version.to_owned(),
            size: [new.plain.width(), new.plain.height()],
            tip,
            source_size: Some(new.source_size),
            crop: Some(new.crop),
            background_limit: new.limit,
            more: Map::new(),
        };
        let v = Version { folder, key, info };
        let store = || -> Result<()> {
            fs::create_dir_all(v.step("")).at(&v.folder)?;
            v.save()?;
            cutout::join(new.plain, new.alpha).save(v.picture())?;
            new.plain.save(v.step("4_cropped.png"))?;
            fs::copy(new.enlarged, v.step("3_enlarged-4x.png")).at(new.enlarged)?;
            let ext = new.source.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            fs::copy(new.source, v.step(&format!("2_ai-result.{ext}"))).at(new.source)?;
            let (mut w, _) = self.put_pictures(&v)?;
            w.place(&v, new.place)?;
            w.list(&self.versions()?);
            if w.project["preview"].is_null() {
                let [r, g, b] = self.background();
                let mut preview = RgbaImage::from_pixel(SMALL.0, SMALL.1, image::Rgba([r, g, b, 255]));
                image::imageops::overlay(&mut preview, &small(&v, new.place)?, 0, 0);
                DynamicImage::from(preview).into_rgb8().save(self.wallpaper().join("preview.jpg"))?;
                w.project["preview"] = "preview.jpg".into();
            }
            self.save(&w)
        };
        if let Err(problem) = store() {
            // The wallpaper files are written last, so only the new files have to go
            let _ = self.remove_asset(&v.asset());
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
        let (mut w, place) = self.put_pictures(&v)?;
        w.place(&v, place.ok_or_else(|| Problem::new("noLayer", &v.info.label))?)?;
        self.save(&w)
    }

    /// Replaces the finished picture (same size) and the tip of the cigarette. `limit` is the new
    /// strength if the background was removed again. The files before the change are kept in
    /// `characters/_removed`.
    pub fn edit(&self, key: &str, new: Option<&RgbaImage>, tip: Option<[i64; 2]>, limit: Option<u8>) -> Result<()> {
        let mut v = self.version(key)?;
        let place = self.place_of(&v)?;
        let cigarette = v.cigarette()?;
        let mut files = vec![v.folder.join("info.json"), v.picture()];
        let layers = [v.step("5_no-cigarette.png"), v.step("5_cigarette-only.png")];
        if cigarette.is_some() {
            files.extend(layers.clone());
        }
        let kept = self.characters().join("_removed");
        let kept = kept.join(format!("{} {} before-edit", key.replace('/', "_"), now("%Y-%m-%d_%H-%M-%S")));
        fs::create_dir_all(&kept).at(&kept)?;
        let copy_of = |file: &Path| kept.join(file.file_name().unwrap_or_default());
        for file in &files {
            fs::copy(file, copy_of(file)).at(file)?;
        }
        let mut store = || -> Result<()> {
            if let Some(new) = new {
                if let Some(at) = cigarette {
                    let (mut without, mut only) = (cutout::open(&layers[0])?, cutout::open(&layers[1])?);
                    cutout::follow(&cutout::open(&v.picture())?, new, &mut without, &mut only, at);
                    without.save(&layers[0])?;
                    only.save(&layers[1])?;
                }
                new.save(v.picture())?;
            }
            v.info.tip = tip;
            if limit.is_some() {
                v.info.background_limit = limit;
            }
            v.save()?;
            let mut w = if new.is_some() { self.put_pictures(&v)?.0 } else { self.load()? };
            w.place(&v, place)?;
            self.save(&w)
        };
        let done = store();
        if done.is_err() {
            for file in &files {
                let _ = fs::copy(copy_of(file), file);
            }
            let _ = self.version(key).and_then(|v| self.put_pictures(&v));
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
        if let Some(label) = label {
            v.info.label = label.to_owned();
            v.save()?;
        }
        w.list(&self.versions()?);
        self.save(&w)
    }

    /// Takes a version out of the wallpaper. Its folder is moved to `characters/_removed`.
    pub fn remove(&self, key: &str) -> Result<()> {
        let v = self.version(key)?;
        if self.versions()?.len() < 2 {
            return Err(Problem::new("lastPicture", &v.info.label));
        }
        let mut w = self.load()?;
        let mut layers: Vec<usize> = w.layer(&v).into_iter().chain(w.cigarette_layer(&v)).collect();
        layers.sort_unstable_by(|a, b| b.cmp(a));
        for i in layers {
            w.objects_mut().remove(i);
        }
        w.set_smoke(&v.value(), None);
        if let Some(options) = w.project["general"]["properties"][PROP]["options"].as_array_mut() {
            options.retain(|o| o["value"] != v.value());
        }
        let removed = self.characters().join("_removed");
        fs::create_dir_all(&removed).at(&removed)?;
        let to = removed.join(format!("{} {}", v.key.replace('/', "_"), now("%Y-%m-%d_%H-%M-%S")));
        fs::rename(&v.folder, &to).at(&v.folder)?;
        let left = self.versions()?;
        w.list(&left);
        if let Err(problem) = self.save(&w) {
            let _ = fs::rename(&to, &v.folder);
            return Err(problem);
        }
        tidy(v.folder.parent().unwrap_or(&v.folder), &self.characters());
        self.remove_asset(&v.asset())?;
        self.remove_asset(&(v.asset() + "_cigarette"))
    }

    /// Position for a new version of an existing pose, so the body does not jump when switching.
    /// `None` if there is no such pose or the pictures do not match.
    pub fn same_spot(
        &self, character: &str, pose: &str, source: [u32; 2], crop: [i64; 4], factor: f64, size: [u32; 2],
    ) -> Result<Option<Place>> {
        let prefix = format!("{}/{}/", slug(character), slug(pose));
        let w = self.load()?;
        for v in self.versions()?.iter().filter(|v| v.key.starts_with(&prefix)) {
            let (Some(old_source), Some(old_crop)) = (v.info.source_size, v.info.crop) else { continue };
            let ([aw, ah], [bw, bh]) = (old_source.map(f64::from), source.map(f64::from));
            if (aw / ah - bw / bh).abs() > 0.01 {
                continue;
            }
            let Ok(old) = w.place_of(v) else { continue };
            let old_size = v.info.size.map(f64::from);
            let old_factor = old_size[0] / (old_crop[2] - old_crop[0]) as f64;
            let r = bw / aw;
            // The centre of the new picture in its source, then the same point in the old picture
            let centre = [0, 1].map(|i| crop[i] as f64 + size[i] as f64 / 2.0 / factor);
            let at = [0, 1].map(|i| (centre[i] / r - old_crop[i] as f64) * old_factor);
            return Ok(Some(Place {
                x: old.x + (at[0] - old_size[0] / 2.0) * old.scale,
                y: old.y - (at[1] - old_size[1] / 2.0) * old.scale,
                scale: old.scale * old_factor / r / factor,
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
    }

    #[test]
    fn places_in_file_names() {
        let name = |x, scale| place_name(Place { x, y: 540.4, scale }, 50.0);
        assert_eq!(name(940.0, 0.4), "middle_y540_zoom40.0"); // 50 * 0.4 = 20 to the right
        assert_eq!(name(820.0, 0.4), "left120_y540_zoom40.0");
        assert_eq!(name(960.0, 0.452), "right23_y540_zoom45.2");
    }

    #[test]
    fn names_in_the_list() {
        assert_eq!(auto_label("Alice", "Sitting", "Original"), "Alice: Sitting");
        assert_eq!(auto_label("Alice", "Sitting", "Mouth closed"), "Alice: Sitting, mouth closed");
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
