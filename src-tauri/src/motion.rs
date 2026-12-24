//! Moving characters: breathing, a slight sway, loose hair and blinking.
//!
//! `motion.json` in the folder of a version tells where the body, the eyes and the hair are on its
//! picture, `motion-hair.png` has the painted hair. From these come the settings and the mask of one
//! effect that is the same for all characters (`motion/character_motion.frag`), so it works for every
//! pose. A new version of the same pose takes them over, see `Project::follow_pose`.

use std::fs;
use std::path::PathBuf;

use image::{GrayImage, RgbImage, Rgb, RgbaImage};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::align::{self, Shades};
use crate::cutout;
use crate::items;
use crate::problem::{At, Result};
use crate::change::or_changing;
use crate::project::{Info, Project, Version, Wallpaper, has_script, order, read, write};

const EFFECT: &str = "effects/character_motion/effect.json";
/// The script finds the effect by this name.
const EFFECT_NAME: &str = "Character motion";
const FRAGMENT: &str = include_str!("motion/character_motion.frag");
const VERTEX: &str = include_str!("motion/character_motion.vert");
const STATE_JS: &str = include_str!("motion/motion_state.js");
const MOTION_JS: &str = include_str!("motion/characters_motion.js");
const CIGARETTE_JS: &str = include_str!("scripts/cigarette_position.js");
/// The painted hair has half the size of the picture.
const PART: u32 = 2;
/// Width of the soft edge of the hair, compared to the way from the waist to the neck.
const SOFT: f64 = 0.03;
const SWITCH: &str = "charactermotion";

pub(crate) type Point = [f64; 2];
type Color = [f64; 3];

/// All places are in pixels of the finished picture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Eye {
    pub corners: [Point; 2],
    /// Highest point of the upper lashes.
    pub top: Point,
    /// Lowest point of the eye.
    pub bottom: Point,
    /// The skin above and below, taken from the picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<[Color; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub strength: f64,
    pub speed: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Blink {
    pub speed: f64,
    /// How long the eyes stay open. 1 is about 5 seconds.
    pub pause: f64,
    /// Thickness of the upper lashes, compared to the open eye.
    pub lash: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hair {
    /// Where it grows: the further away, the more it moves.
    pub top: Point,
    /// From there to the tips.
    pub length: f64,
    pub strength: f64,
    /// How much of it are waves that run through the hair, next to being pushed as a whole.
    pub waves: f64,
    pub speed: f64,
}

/// `motion.json` of a version. Strengths go from 0 (off) to 2, 1 is normal, also for the speed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Motion {
    /// Off: it stands still, but everything is kept for later.
    pub on: bool,
    /// What stands still: the feet, or the lower edge of the picture.
    pub feet: Point,
    pub waist: Point,
    /// Middle of the rib cage and half of its width.
    pub chest: Point,
    pub width: f64,
    pub neck: Point,
    pub sway: Part,
    /// Hips and knees: the weight goes from one leg to the other.
    pub legs: Part,
    pub breathing: Part,
    /// Sway, legs and breathing always have the same rhythm instead of a random one.
    #[serde(default)]
    pub steady: bool,
    pub hair: Option<Hair>,
    /// None, one or two.
    pub eyes: Vec<Eye>,
    pub blink: Blink,
}

/// Where a point of one picture is on another one of the same pose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Alignment {
    pub scale: f64,
    pub offset: Point,
}

impl Alignment {
    /// `None` if the pictures the AI made have other proportions, so they cannot be compared.
    pub fn new(old: &Info, source: [u32; 2], crop: [i64; 4], factor: f64) -> Option<Self> {
        let (old_source, old_crop) = (old.source_size?, old.crop?);
        let ([aw, ah], [bw, bh]) = (old_source.map(f64::from), source.map(f64::from));
        if (aw / ah - bw / bh).abs() > 0.01 {
            return None;
        }
        let old_factor = f64::from(old.size[0]) / (old_crop[2] - old_crop[0]) as f64;
        let r = bw / aw;
        Some(Self {
            scale: r * factor / old_factor,
            offset: [0, 1].map(|i| (old_crop[i] as f64 * r - crop[i] as f64) * factor),
        })
    }
    /// Puts one character on the other, for pictures with other proportions.
    fn of_shapes(old: &RgbaImage, new: &RgbaImage) -> Option<Self> {
        let shape = |picture: &RgbaImage| -> Option<[f64; 3]> {
            let filled = || picture.enumerate_pixels().filter(|(_, _, p)| p.0[3] > 128);
            let (top, bottom) = (filled().map(|p| p.1).min()?, filled().map(|p| p.1).max()?);
            let (left, right) = (filled().map(|p| p.0).min()?, filled().map(|p| p.0).max()?);
            Some([f64::from(left + right) / 2.0, f64::from(top), f64::from(bottom - top).max(1.0)])
        };
        let ([ax, ay, ah], [bx, by, bh]) = (shape(old)?, shape(new)?);
        let scale = bh / ah;
        Some(Self { scale, offset: [bx - ax * scale, by - ay * scale] })
    }
    pub fn apply(&self, p: Point) -> Point {
        [0, 1].map(|i| p[i] * self.scale + self.offset[i])
    }
    pub fn back(&self, p: Point) -> Point {
        [0, 1].map(|i| (p[i] - self.offset[i]) / self.scale)
    }
}

pub(crate) fn minus(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
pub(crate) fn middle(a: Point, b: Point) -> Point {
    [0, 1].map(|i| (a[i] + b[i]) / 2.0)
}
pub(crate) fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
pub(crate) fn length(a: Point) -> f64 {
    a[0].hypot(a[1])
}

impl Eye {
    /// The way from the first corner to the second one, and the direction of "down" for this eye.
    fn axes(&self) -> (f64, Point, Point) {
        let line = minus(self.corners[1], self.corners[0]);
        let width = length(line).max(1.0);
        let right = [line[0] / width, line[1] / width];
        (width, right, [-right[1], right[0]])
    }
    /// The upper lid, an arch from corner to corner. `height` makes it higher.
    pub(crate) fn lid(&self, height: f64) -> Vec<Point> {
        let (width, right, down) = self.axes();
        let from = minus(self.top, self.corners[0]);
        let (top, high) = (dot(from, right) / width, dot(from, down) * height);
        let top = top.clamp(0.05, 0.95);
        let point = |n: f64| {
            let away = (n - top) / if n < top { top } else { 1.0 - top };
            let up = high * (1.0 - away * away);
            [0, 1].map(|i| self.corners[0][i] + right[i] * n * width + down[i] * up)
        };
        (0..=20).map(|i| point(f64::from(i) / 20.0)).collect()
    }
    /// The effect expects the corners so that the lower lid is below the line through them.
    fn sorted(mut self) -> Self {
        let (_, _, down) = self.axes();
        if dot(minus(self.bottom, self.top), down) < 0.0 {
            self.corners.reverse();
        }
        self
    }
    /// The color of the skin above and below the eye. Hair and lines in front of it do not count.
    fn skin_of(&self, picture: &RgbaImage) -> [Color; 2] {
        let (width, right, down) = self.axes();
        let whole = dot(minus(self.bottom, self.top), down).max(1.0);
        let row = |from: Point, away: f64| -> Color {
            let start = self.corners[0];
            let depth = dot(minus(from, start), down) + away;
            let mut found: Vec<Color> = (0..=16)
                .filter_map(|i| {
                    let along = width * (0.3 + 0.4 * f64::from(i) / 16.0);
                    let at = [0, 1].map(|k| (start[k] + right[k] * along + down[k] * depth).round());
                    let inside = at[0] >= 0.0 && at[1] >= 0.0;
                    let pixel = inside.then(|| picture.get_pixel_checked(at[0] as u32, at[1] as u32)).flatten()?;
                    (pixel.0[3] > 200).then(|| [0, 1, 2].map(|k| f64::from(pixel.0[k]) / 255.0))
                })
                .collect();
            if found.is_empty() {
                return [0.85, 0.7, 0.63];
            }
            found.sort_by(|a, b| a.iter().sum::<f64>().total_cmp(&b.iter().sum()));
            let middle = &found[found.len() / 3..found.len() - found.len() / 3];
            [0, 1, 2].map(|k| middle.iter().map(|c| c[k]).sum::<f64>() / middle.len() as f64)
        };
        [row(self.top, -whole * 0.35), row(self.bottom, whole * 0.5)]
    }
}

impl Motion {
    /// The content of a `motion.json`, also of an older one.
    pub fn from_file(mut motion: Value) -> serde_json::Result<Self> {
        // Up to 1.8.0 the legs were a part of the sway
        if motion["sway"].is_object() && motion["legs"].is_null() {
            motion["legs"] = motion["sway"].clone();
        }
        serde_json::from_value(motion)
    }
    /// Brings everything into the range the effect knows and takes the skin from the picture.
    fn fitted(mut self, picture: &RgbaImage) -> Self {
        let speed = |n: f64| n.clamp(0.3, 3.0);
        for part in [&mut self.sway, &mut self.legs, &mut self.breathing] {
            *part = Part { strength: part.strength.clamp(0.0, 2.0), speed: speed(part.speed) };
        }
        let Blink { speed: fast, pause, lash } = self.blink;
        self.blink = Blink { speed: speed(fast), pause: speed(pause), lash: lash.clamp(0.1, 0.8) };
        self.width = self.width.max(1.0);
        if let Some(hair) = &mut self.hair {
            hair.strength = hair.strength.clamp(0.0, 2.0);
            hair.waves = hair.waves.clamp(0.0, 2.0);
            hair.speed = speed(hair.speed);
            hair.length = hair.length.max(1.0);
        }
        self.eyes.truncate(2);
        self.eyes = self.eyes.into_iter().map(Eye::sorted).collect();
        for eye in &mut self.eyes {
            eye.skin = Some(eye.skin_of(picture));
        }
        self
    }

    /// Puts everything on the same spots of another picture. `way` is where they should be; what was
    /// drawn a little elsewhere is looked for. Also returns the way of the head, for the hair. `None`
    /// if there is no way and the head was not found.
    fn moved(mut self, way: Option<Alignment>, old: &RgbaImage, new: &RgbaImage) -> Option<(Self, Alignment)> {
        let known = way.is_some();
        let way = way.or_else(|| Alignment::of_shapes(old, new))?;
        let (old, new) = (Shades::new(old), Shades::new(new));
        let torso = length(minus(self.neck, self.waist)).max(1.0);
        // The head reaches from the neck about 0.65 of the torso up
        let up = minus(self.neck, self.waist).map(|n| n * 0.33);
        let face = match self.eyes.as_slice() {
            [] => [self.neck[0] + up[0], self.neck[1] + up[1]],
            [eye, ..] => {
                let last = self.eyes.last().unwrap_or(eye);
                middle(middle(eye.top, eye.bottom), middle(last.top, last.bottom))
            }
        };
        let head = align::find(&old, &new, way, face, torso * 0.4, torso * 0.3, 0.12);
        let head = head.or(known.then_some(way))?;

        // The clothes may be others, so these only move if they are found
        for p in [&mut self.neck, &mut self.chest, &mut self.waist] {
            let there = align::find(&old, &new, head, *p, torso * 0.35, torso * 0.1, 0.0);
            *p = there.unwrap_or(head).apply(*p);
        }
        self.feet = way.apply(self.feet);
        self.width *= head.scale;
        if let Some(hair) = &mut self.hair {
            hair.top = head.apply(hair.top);
            hair.length *= head.scale;
        }
        for eye in &mut self.eyes {
            let width = eye.axes().0;
            let there = align::find(&old, &new, head, middle(eye.top, eye.bottom), width * 0.8, width * 0.35, 0.06);
            let there = there.unwrap_or(head);
            for p in eye.corners.iter_mut().chain([&mut eye.top, &mut eye.bottom]) {
                *p = there.apply(*p);
            }
        }
        Some((self, head))
    }

    /// The settings of the effect.
    fn constants(&self, size: [u32; 2]) -> Value {
        let text = |numbers: &[f64]| numbers.iter().map(|n| format!("{n:.5}")).collect::<Vec<_>>().join(" ");
        let pair = |a: Point, b: Point| text(&[a[0], a[1], b[0], b[1]]);
        let (top, long, loose, waves) =
            self.hair.as_ref().map_or(([0.0; 2], 1.0, 0.0, 0.0), |h| (h.top, h.length, h.strength, h.waves));
        let mut all = Map::new();
        let mut put = |name: String, value: Value| all.insert(name, value);
        put("size".into(), text(&size.map(f64::from)).into());
        put("legs".into(), pair(self.feet, self.waist).into());
        put("chest".into(), pair(self.chest, self.neck).into());
        put("width".into(), self.width.into());
        put("hair".into(), text(&[top[0], top[1], long]).into());
        put("strength".into(), text(&[self.sway.strength, self.breathing.strength, loose, waves]).into());
        put("lower".into(), self.legs.strength.into());
        put("lash".into(), self.blink.lash.into());
        for i in 0..2 {
            let eye = self.eyes.get(i);
            let (corners, lids) = eye.map_or_else(
                || (text(&[0.0; 4]), text(&[0.0; 4])),
                |e| (pair(e.corners[0], e.corners[1]), pair(e.top, e.bottom)),
            );
            let [above, below] = eye.and_then(|e| e.skin).unwrap_or([[0.0; 3]; 2]);
            for (name, value) in [("corners", corners), ("lids", lids), ("above", text(&above)), ("below", text(&below))] {
                put(format!("{name}{}", i + 1), value.into());
            }
        }
        Value::Object(all)
    }

    fn mask(&self, hair: &GrayImage) -> RgbImage {
        let sigma = length(minus(self.neck, self.waist)) * SOFT / f64::from(PART);
        let soft = image::imageops::fast_blur(hair, sigma.max(0.5) as f32);
        RgbImage::from_fn(hair.width(), hair.height(), |x, y| {
            // Reaches a little further than the painted part
            let edge = (f32::from(soft.get_pixel(x, y).0[0]) * 1.8).min(255.0) as u8;
            Rgb([edge, hair.get_pixel(x, y).0[0], 0])
        })
    }
}

impl Version {
    fn motion_file(&self) -> PathBuf {
        self.folder.join("motion.json")
    }
    fn hair_file(&self) -> PathBuf {
        self.folder.join("motion-hair.png")
    }
    fn mask_size(&self) -> (u32, u32) {
        (self.info.size[0].div_ceil(PART), self.info.size[1].div_ceil(PART))
    }
    pub fn was_set_up(&self) -> bool {
        self.motion_file().exists()
    }
    /// `None` if it was never set up.
    pub fn motion(&self) -> Result<Option<Motion>> {
        let path = self.motion_file();
        if !path.exists() {
            return Ok(None);
        }
        Motion::from_file(read(&path)?).at(&path).map(Some)
    }
    /// How it moves now.
    fn moving(&self) -> Result<Option<Motion>> {
        Ok(self.motion()?.filter(|m| m.on))
    }
    /// The painted hair, black if there is none.
    pub fn hair(&self) -> Result<GrayImage> {
        let (path, size) = (self.hair_file(), self.mask_size());
        if !path.exists() {
            return Ok(GrayImage::new(size.0, size.1));
        }
        let hair = image::open(&path).at(&path)?.into_luma8();
        Ok(if hair.dimensions() == size {
            hair
        } else {
            image::imageops::resize(&hair, size.0, size.1, image::imageops::FilterType::Triangle)
        })
    }
    fn write_motion(&self, motion: Motion, hair: Option<&GrayImage>) -> Result<()> {
        if let Some(hair) = hair {
            hair.save(self.hair_file()).at(&self.hair_file())?;
        }
        write(&self.motion_file(), &motion.fitted(&cutout::open(&self.picture())?))
    }
    /// What its cigarette is held by.
    fn mouth(&self) -> Result<Option<Point>> {
        if let Some(i) = self.layers().find(|i| i.kind == items::CIGARETTE) {
            return Ok(Some([i.x, i.y]));
        }
        let cut_out = self.cigarette()?.map(|[x, y, n]| [x + n / 2.0, y + n / 2.0]);
        Ok(cut_out.or(self.info.tip.map(|t| t.map(|n| n as f64))))
    }
    fn mask_asset(&self) -> String {
        self.asset() + "_motion"
    }
}

impl Project {
    /// Changes how a version moves. `hair` is the painted hair in white.
    pub fn save_motion(&self, key: &str, motion: Motion, hair: &GrayImage) -> Result<()> {
        let v = self.version(key)?;
        let place = self.place_of(&v)?;
        v.write_motion(motion, Some(hair))?;
        self.put_motion(&v)?;
        let mut w = self.load()?;
        // The cigarette and the smoke get scripts that follow the character
        self.put_items(&v)?;
        w.place(&v, place)?;
        self.save(&mut w)
    }

    /// The mask and the effect in the wallpaper's folder. Takes the mask out if the version does not move.
    pub(crate) fn put_motion(&self, v: &Version) -> Result<()> {
        let asset = v.mask_asset();
        let Some(motion) = v.moving()? else { return self.remove_asset(&asset) };
        self.put_texture(&asset, &motion.mask(&v.hair()?))?;
        let folder = self.wallpaper();
        let material = "materials/effects/character_motion.json";
        let shaders = [("shaders/effects/character_motion.frag", FRAGMENT), ("shaders/effects/character_motion.vert", VERTEX)];
        for file in [EFFECT, material, shaders[0].0] {
            let parent = folder.join(file).parent().map(PathBuf::from).unwrap_or_default();
            fs::create_dir_all(&parent).at(&parent)?;
        }
        for (file, text) in shaders {
            let path = folder.join(file);
            fs::write(&path, text.replace("\r\n", "\n")).at(&path)?;
        }
        write(&folder.join(material), &json!({ "passes": [{
            "blending": "normal", "cullmode": "nocull", "depthtest": "disabled", "depthwrite": "disabled",
            "shader": "effects/character_motion",
        }]}))?;
        write(&folder.join(EFFECT), &json!({
            "version": 1, "replacementkey": "character_motion", "name": EFFECT_NAME, "description": "",
            "group": "animate", "passes": [{ "material": material }],
            "dependencies": [material, shaders[0].0, shaders[1].0],
        }))
    }
    /// After the picture was changed: the skin around the eyes may have another color now.
    pub(crate) fn refresh_motion(&self, v: &Version) -> Result<()> {
        match v.motion()? {
            Some(motion) => v.write_motion(motion, None),
            None => Ok(()),
        }
    }

    /// A new version of a pose that already moves moves in the same way.
    pub(crate) fn follow_pose(&self, v: &Version) -> Result<()> {
        match self.pose_motion(v)? {
            Some((motion, hair)) => v.write_motion(motion, Some(&hair)),
            None => Ok(()),
        }
    }

    /// The points and the painted hair of another version of the same pose, on the same spots of this
    /// picture. An AI never draws a pose twice in exactly the same way, so they are looked for.
    pub fn pose_motion(&self, v: &Version) -> Result<Option<(Motion, GrayImage)>> {
        let way = |other: &Version| {
            let (source, crop) = (v.info.source_size?, v.info.crop?);
            let factor = f64::from(v.info.size[0]) / (crop[2] - crop[0]) as f64;
            Alignment::new(&other.info, source, crop, factor)
        };
        let pose = |key: &str| key.rsplit_once('/').map(|(pose, _)| pose.to_owned());
        for other in self.versions()?.iter().filter(|o| o.key != v.key && pose(&o.key) == pose(&v.key)) {
            let Some(motion) = other.motion()? else { continue };
            let (before, now) = (cutout::open(&other.picture())?, cutout::open(&v.picture())?);
            let Some((motion, way)) = motion.moved(way(other), &before, &now) else { continue };
            let old = other.hair()?;
            let (w, h) = v.mask_size();
            let part = f64::from(PART);
            let hair = GrayImage::from_fn(w, h, |x, y| {
                let [x, y] = way.back([x, y].map(|n| (f64::from(n) + 0.5) * part)).map(|n| (n / part - 0.5) as f32);
                let inside = x > -0.5 && y > -0.5 && x < old.width() as f32 - 0.5 && y < old.height() as f32 - 0.5;
                let at = |n: f32, end: u32| n.clamp(0.0, end as f32 - 1.0);
                let pixel = inside.then(|| {
                    image::imageops::interpolate_bilinear(&old, at(x, old.width()), at(y, old.height()))
                });
                pixel.flatten().unwrap_or(image::Luma([0]))
            });
            return Ok(Some((motion, hair)));
        }
        Ok(None)
    }
}

/// Name and text of the settings in Wallpaper Engine, and what they belong to: sliders are only shown
/// while that switch is on. They change what was set in this program, 1 leaves it as it is.
const SETTINGS: [(&str, &str, Option<&str>); 18] = [
    (SWITCH, "Character motion", None),
    ("motionblink", "Blinking", None),
    ("motionblinkspeed", "Blink speed", Some("motionblink")),
    ("motionblinkpause", "Time between blinks", Some("motionblink")),
    ("motionhair", "Hair in the wind", None),
    ("motionhairstrength", "Hair strength", Some("motionhair")),
    ("motionhairwaves", "Hair waves", Some("motionhair")),
    ("motionhairspeed", "Hair speed", Some("motionhair")),
    (RHYTHM, "Body rhythm", None),
    ("motionsway", "Body sway", None),
    ("motionswaystrength", "Sway strength", Some("motionsway")),
    ("motionswayspeed", "Sway speed", Some("motionsway")),
    ("motionlegs", "Legs and hips", None),
    ("motionlegsstrength", "Legs and hips strength", Some("motionlegs")),
    ("motionlegsspeed", "Legs and hips speed", Some("motionlegs")),
    ("motionbreathing", "Breathing", None),
    ("motionbreathingstrength", "Breathing strength", Some("motionbreathing")),
    ("motionbreathingspeed", "Breathing speed", Some("motionbreathing")),
];
const GROUP: &str = "groupcharactermotion";
const RHYTHM: &str = "motionrhythm";

impl Wallpaper {
    /// Gives every version its effect, or takes it out, and shows the settings if anything moves.
    pub(crate) fn motions(&mut self, versions: &[Version]) -> Result<()> {
        let mut table = Map::new();
        let mut moving = Vec::new();
        for v in versions {
            let Some(layer) = self.layer(v) else { continue };
            let motion = v.moving()?;
            self.put_effect(layer, v, motion.as_ref());
            self.put_cigarette_script(v, motion.is_some());
            let Some(motion) = motion else { continue };
            moving.push(v.value());
            let mut entry = json!({ "speeds": {
                "sway": motion.sway.speed, "legs": motion.legs.speed, "breathing": motion.breathing.speed, "blink": motion.blink.speed,
                "pause": motion.blink.pause, "hair": motion.hair.as_ref().map_or(1.0, |h| h.speed),
            }});
            if let (Some(at), Ok(place)) = (v.mouth()?, self.place_of(v)) {
                entry["mouth"] = json!({
                    "at": at, "scale": place.scale, "feet": motion.feet, "waist": motion.waist, "chest": motion.chest,
                    "neck": motion.neck, "width": motion.width, "sway": motion.sway.strength,
                    "legs": motion.legs.strength,
                    "breathing": motion.breathing.strength,
                });
            }
            if motion.steady {
                entry["steady"] = true.into();
            }
            table.insert(v.value(), entry);
        }
        let state = STATE_JS.replace("\r\n", "\n").replace("export function", "function");
        let script = MOTION_JS
            .replace("\r\n", "\n")
            .replace("//#include motion_state.js\n", &state)
            .replace("%s", &Value::Object(table).to_string());
        if let Some(group) = self.group_mut() {
            let ours = has_script(&group["angles"], EFFECT_NAME);
            if !moving.is_empty() {
                let value = if group["angles"].is_object() { group["angles"]["value"].take() } else { group["angles"].take() };
                group["angles"] = json!({ "script": script, "value": value });
            } else if ours {
                group["angles"] = group["angles"]["value"].take();
            }
        }
        let count = versions.iter().filter(|v| self.layer(v).is_some()).count();
        self.motion_settings(&moving, count);
        Ok(())
    }

    fn put_effect(&mut self, layer: usize, v: &Version, motion: Option<&Motion>) {
        let ids = [self.top_id() + 1, self.top_id() + 2];
        let layer = &mut self.objects_mut()[layer];
        let old = layer["effects"].as_array().and_then(|all| all.iter().position(|e| e["file"] == EFFECT));
        let Some(motion) = motion else {
            // Reading with [] would add an empty field to the layers without effects
            if let (Some(i), Some(layer)) = (old, layer.as_object_mut()) {
                let left = layer["effects"].as_array_mut().map_or(0, |effects| {
                    effects.remove(i);
                    effects.len()
                });
                if left == 0 {
                    layer.shift_remove("effects");
                }
            }
            return;
        };
        let id = |e: &Value, new: u64| if e["id"].is_null() { new.into() } else { e["id"].clone() };
        let old_effect = old.map(|i| layer["effects"][i].clone()).unwrap_or_default();
        let effect = json!({
            "file": EFFECT, "id": id(&old_effect, ids[0]), "name": EFFECT_NAME,
            "passes": [{
                "constantshadervalues": motion.constants(v.info.size), "id": id(&old_effect["passes"][0], ids[1]),
                "textures": [null, v.mask_asset()],
            }],
            "visible": { "user": SWITCH, "value": true },
        });
        match (old, layer["effects"].as_array_mut()) {
            (Some(i), Some(effects)) => effects[i] = effect,
            // Before others that were added in the editor, they work on the moving picture
            (None, Some(effects)) => effects.insert(0, effect),
            _ => layer["effects"] = json!([effect]),
        }
    }

    /// A cigarette that was cut out of the picture has no script of its own.
    fn put_cigarette_script(&mut self, v: &Version, moves: bool) {
        let Some(i) = self.cigarette_layer(v) else { return };
        let origin = &mut self.objects_mut()[i]["origin"];
        if moves && origin.is_string() {
            *origin = json!({ "script": CIGARETTE_JS.replace("\r\n", "\n"), "value": origin.take() });
        } else if !moves && has_script(origin, "characterShift") {
            *origin = origin["value"].take();
        }
    }

    /// The category in Wallpaper Engine. Shown for the characters that move.
    fn motion_settings(&mut self, moving: &[String], all: usize) {
        let Some(at) = self.room_for_motion(!moving.is_empty()) else { return };
        let Some(properties) = self.project["general"]["properties"].as_object_mut() else { return };
        let chosen: Vec<String> = moving.iter().map(|id| format!("character.value == '{id}'")).collect();
        let chosen = (moving.len() < all).then(|| or_changing(&chosen.join(" || ")));
        properties.entry(GROUP).or_insert_with(|| json!({
            "index": 0, "open": false, "order": at, "text": "Character Motion", "type": "group", "value": "",
        }));
        let mut before = at;
        for (name, text, switch) in &SETTINGS {
            if !properties.contains_key(*name) {
                make_room(properties, before + 1);
            }
            let setting = properties.entry(*name).or_insert_with(|| {
                let order = before + 1;
                if *name == RHYTHM {
                    let option = |label: &str, value: &str| json!({ "label": label, "value": value });
                    json!({
                        "index": 0, "options": [
                            option("As set for the character", "own"), option("Random", "random"), option("Steady", "steady"),
                        ],
                        "order": order, "text": text, "type": "combo", "value": "own",
                    })
                } else if switch.is_some() {
                    json!({
                        "condition": "", "fraction": true, "index": 0, "max": 3.0, "min": 0.1, "order": order,
                        "precision": 2, "step": 0.05, "text": text, "type": "slider", "value": 1.0,
                    })
                } else {
                    json!({ "index": 0, "order": order, "text": text, "type": "bool", "value": true })
                }
            });
            before = order(setting);
            let mut needs: Vec<String> = chosen.iter().cloned().collect();
            if *name != SWITCH {
                needs.push(format!("{SWITCH}.value"));
            }
            needs.extend(switch.map(|s| format!("{s}.value")));
            if needs.is_empty() {
                if let Some(setting) = setting.as_object_mut() {
                    setting.shift_remove("condition");
                }
            } else {
                setting["condition"] = needs.join(" && ").into();
            }
        }
    }

    /// Where the category starts: after the one of the cigarette. Takes the settings out if nothing moves.
    fn room_for_motion(&mut self, moves: bool) -> Option<i64> {
        let properties = self.project["general"]["properties"].as_object_mut()?;
        if !moves {
            properties.retain(|name, _| name != GROUP && !SETTINGS.iter().any(|s| s.0 == name));
            return None;
        }
        if let Some(group) = properties.get(GROUP) {
            return Some(order(group));
        }
        let before = properties.get("groupcigarette").or(properties.get("character")).map(order)?;
        let next = properties.values().filter(|p| p["type"] == "group").map(order).filter(|n| *n > before).min();
        let at = next.unwrap_or_else(|| properties.values().map(order).max().unwrap_or(before) + 1);
        make_room(properties, at);
        Some(at)
    }
}

/// Everything from this place on moves down by one.
pub(crate) fn make_room(properties: &mut Map<String, Value>, at: i64) {
    for (_, p) in properties.iter_mut().filter(|(_, p)| order(p) >= at) {
        p["order"] = (order(p) + 1).into();
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{NewVersion, Place};
    use crate::templates::Start;
    use image::{Luma, Rgba};

    fn motion() -> Motion {
        // The corners are given from right to left
        let eye = Eye { corners: [[60.0, 30.0], [40.0, 30.0]], top: [50.0, 26.0], bottom: [50.0, 34.0], skin: None };
        Motion {
            on: true, feet: [50.0, 200.0], waist: [50.0, 100.0], chest: [50.0, 80.0], width: 20.0, neck: [50.0, 60.0],
            sway: Part { strength: 1.0, speed: 1.0 }, legs: Part { strength: 0.5, speed: 1.0 }, breathing: Part { strength: 9.0, speed: 0.5 }, steady: false, hair: Some(Hair { top: [50.0, 10.0], length: 40.0, strength: 1.0, waves: 1.0, speed: 1.5 }),
            eyes: vec![eye], blink: Blink { speed: 1.0, pause: 2.0, lash: 0.4 },
        }
    }

    #[test]
    fn a_character_moves_and_new_versions_of_the_pose_too() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::Empty).unwrap();
        let p = Project::open(&root).unwrap();
        let source = top.path().join("picture.png");
        RgbaImage::new(100, 200).save(&source).unwrap();
        // Blue skin above the eye, red below
        let plain = |w, h, split| RgbImage::from_fn(w, h, |_, y| if y < split { Rgb([0, 0, 255]) } else { Rgb([255, 0, 0]) });
        let place = Place { x: 900.0, y: 500.0, scale: 0.5 };
        let add = |pose: &str, version: &str, plain: &RgbImage, crop: [i64; 4]| {
            let alpha = GrayImage::from_pixel(plain.width(), plain.height(), Luma([255]));
            p.add(&NewVersion {
                character: "Alice", pose, version, label: version, source: &source, source_size: [100, 200],
                enlarged: Some(&source), plain, alpha: &alpha, crop, tip: None, items: Vec::new(), limit: None, place,
            })
            .unwrap()
        };
        let first = add("Standing", "Original", &plain(100, 200, 30), [0, 0, 100, 200]);
        let sitting = add("Sitting", "Original", &plain(100, 200, 30), [0, 0, 100, 200]);
        let settings = |w: &Wallpaper| -> Vec<String> {
            let all = w.project["general"]["properties"].as_object().unwrap();
            let mut all: Vec<_> = all.iter().map(|(name, p)| (order(p), name.clone())).collect();
            all.sort();
            all.into_iter().map(|(_, name)| name).filter(|n| n.contains("motion")).collect()
        };
        let effect = |w: &Wallpaper, v: &Version| w.objects()[w.layer(v).unwrap()].get("effects").cloned();
        let mut w = p.load().unwrap();
        assert!(settings(&w).is_empty() && effect(&w, &first).is_none());
        let before = w.group_mut().unwrap()["angles"].clone();

        // Only the hair at the left is painted
        let hair = GrayImage::from_fn(50, 100, |x, _| Luma([if x < 10 { 255 } else { 0 }]));
        p.save_motion(&first.key, motion(), &hair).unwrap();

        let saved = first.motion().unwrap().unwrap();
        assert_eq!((saved.breathing.strength, saved.eyes[0].corners), (2.0, [[40.0, 30.0], [60.0, 30.0]]));
        assert_eq!(saved.eyes[0].skin, Some([[0.0, 0.0, 1.0], [1.0, 0.0, 0.0]]));
        // A file of 1.8.0: the legs do what the sway did
        let file = first.motion_file();
        let text = fs::read_to_string(&file).unwrap();
        let mut old: Value = serde_json::from_str(&text).unwrap();
        old.as_object_mut().unwrap().shift_remove("legs");
        old["sway"]["strength"] = 0.0.into();
        fs::write(&file, old.to_string()).unwrap();
        assert_eq!(first.motion().unwrap().unwrap().legs.strength, 0.0);
        fs::write(&file, text).unwrap();

        let mut w = p.load().unwrap();
        let first_effect = effect(&w, &first).unwrap();
        let pass = &first_effect[0]["passes"][0];
        assert_eq!(pass["textures"][1], "characters/alice/standing_original_motion");
        assert_eq!(pass["constantshadervalues"]["legs"], "50.00000 200.00000 50.00000 100.00000");
        assert_eq!(pass["constantshadervalues"]["lower"], 0.5);
        assert_eq!(pass["constantshadervalues"]["corners2"], "0.00000 0.00000 0.00000 0.00000");
        assert!(effect(&w, &sitting).is_none());
        let group = w.group_mut().unwrap()["angles"].clone();
        assert_eq!(group["value"], before);
        let script = group["script"].as_str().unwrap();
        assert!(script.contains("CHARACTERS = {\"1\":{\"speeds\":{\"sway\":1.0,\"legs\":1.0,\"breathing\":0.5,\"blink\":1.0,\"pause\":2.0,\"hair\":1.5},\"mouth\":{\"at\":[50.0,34.0]") && script.contains("\nfunction createMotion()"));
        assert!(!script.contains("#include") && !script.contains("%s"));
        let mask = image::open(p.wallpaper().join("materials/characters/alice/standing_original_motion.png")).unwrap();
        let mask = mask.into_rgb8();
        assert!(mask.get_pixel(5, 50).0[..2] == [255, 255] && mask.get_pixel(40, 50).0[..2] == [0, 0]);
        for file in [EFFECT, "materials/effects/character_motion.json", "shaders/effects/character_motion.frag"] {
            assert!(p.wallpaper().join(file).exists(), "{file}");
        }

        // The settings are in one category and only shown for the character that moves
        let names: Vec<_> = [GROUP].into_iter().chain(SETTINGS.map(|s| s.0)).collect();
        assert_eq!(settings(&w), names);
        let condition = |w: &Wallpaper, name: &str| w.project["general"]["properties"][name]["condition"].clone();
        assert_eq!(condition(&w, SWITCH), "(character.value == '1' || characterchange.value != 'off')");
        assert_eq!(
            condition(&w, "motionhairstrength"),
            "(character.value == '1' || characterchange.value != 'off') && charactermotion.value && motionhair.value",
        );
        // A wallpaper from before there was a rhythm: it gets its place in between
        let orders = |w: &Wallpaper| -> Vec<i64> {
            let mut all: Vec<_> = w.project["general"]["properties"].as_object().unwrap().values().map(order).collect();
            all.sort();
            all
        };
        let places = orders(&w);
        w.project["general"]["properties"].as_object_mut().unwrap().shift_remove(RHYTHM);
        p.save(&mut w).unwrap();
        w = p.load().unwrap();
        assert_eq!(settings(&w), names);
        assert_eq!(orders(&w).windows(2).filter(|o| o[0] == o[1]).count(), places.windows(2).filter(|o| o[0] == o[1]).count());

        // What was chosen in the editor stays, and so do the numbers of the effect
        w.project["general"]["properties"]["motionhairstrength"]["value"] = 1.5.into();
        p.save(&mut w).unwrap();
        let w = p.load().unwrap();
        assert_eq!(w.project["general"]["properties"]["motionhairstrength"]["value"], 1.5);
        assert_eq!(effect(&w, &first), Some(first_effect));

        // The same pose from another picture, cut out 10 pixels further right and twice as large
        let red = add("Standing", "Red dress", &plain(160, 400, 60), [10, 0, 90, 200]);
        let copy = red.motion().unwrap().unwrap();
        let near = |a: Point, b: Point| assert!(length(minus(a, b)) < 2.5, "{a:?} {b:?}");
        near(copy.neck, [80.0, 120.0]);
        near([copy.width, copy.hair.as_ref().unwrap().length], [40.0, 80.0]);
        near(copy.eyes[0].top, [80.0, 52.0]);
        near(copy.eyes[0].corners[0], [60.0, 60.0]);
        let hair_before = hair;
        let hair = red.hair().unwrap();
        // The painted 20 pixels at the left: 10 are cut off, the others are twice as wide now
        assert_eq!(hair.dimensions(), (80, 200));
        assert!(hair.get_pixel(5, 90).0 == [255] && hair.get_pixel(15, 90).0 == [0]);
        let w = p.load().unwrap();
        assert_eq!(
            condition(&w, SWITCH),
            "(character.value == '1' || character.value == '3' || characterchange.value != 'off')",
        );
        assert!(add("Lying", "Original", &plain(100, 200, 30), [0, 0, 100, 200]).motion().unwrap().is_none());

        // Another picture: the points stay, the skin is taken from the new one
        let green = RgbaImage::from_pixel(100, 200, Rgba([0, 255, 0, 255]));
        p.edit(&first.key, Some(&green), None, Vec::new(), None).unwrap();
        let after = first.motion().unwrap().unwrap();
        assert_eq!((after.neck, after.eyes[0].skin), (saved.neck, Some([[0.0, 1.0, 0.0]; 2])));

        // Off again: nothing is left in the wallpaper, but it can be turned on again
        p.remove(&red.key).unwrap();
        p.save_motion(&first.key, Motion { on: false, ..after.clone() }, &hair_before).unwrap();
        let mut w = p.load().unwrap();
        assert!(settings(&w).is_empty() && effect(&w, &first).is_none());
        assert_eq!(w.group_mut().unwrap()["angles"], before);
        assert_eq!(first.motion().unwrap(), Some(Motion { on: false, ..after }));
        assert_eq!(first.hair().unwrap(), hair_before);
        assert!(!p.wallpaper().join("materials/characters/alice/standing_original_motion.png").exists());
    }
}
