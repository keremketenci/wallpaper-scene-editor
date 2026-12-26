//! Moving characters: breathing, a slight sway, loose hair and blinking.
//!
//! `motion.json` in the folder of a version tells where the body, the eyes and the hair are on its
//! picture, `motion-hair.png` has the painted hair. From these come the settings and the mask of one
//! effect that is the same for all characters (`motion/character_motion.frag`), so it works for every
//! pose. A new version of the same pose takes them over, see `Project::follow_pose`.

use std::fs;
use std::path::{Path, PathBuf};

use image::{GrayImage, RgbImage, Rgb, RgbaImage};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::accessories;
use crate::align::{self, Shades};
use crate::cutout;
use crate::items;
use crate::lids::{self, Lashes};
use crate::problem::{At, Result};
use crate::change::or_changing;
use crate::choose::{WHO, when};
use crate::project::{Info, Project, Version, Wallpaper, has_script, order, read, write};

pub(crate) const EFFECT: &str = "effects/character_motion/effect.json";
/// The script finds the effect by this name.
const EFFECT_NAME: &str = "Character motion";
const FRAGMENT: &str = include_str!("motion/character_motion.frag");
pub(crate) const VERTEX: &str = include_str!("motion/character_motion.vert");
const STATE_JS: &str = include_str!("motion/motion_state.js");
const MOTION_JS: &str = include_str!("motion/characters_motion.js");
const CIGARETTE_JS: &str = include_str!("scripts/cigarette_position.js");
/// The mask that the effect reads has half the size of the picture.
const PART: u32 = 2;
/// These are parts of the way from the waist to the neck. Soft edge of the hair next to skin, ...
const SOFT: f64 = 0.03;
/// ... of hair that hangs free, ...
const FREE: f64 = 0.09;
/// ... how far around skin the hair is held back, ...
const HOLD: f64 = 0.06;
/// ... and the empty edge that a moving picture gets. The body moves up to 0.2, see `atMost` in the effect.
const ROOM: f64 = 0.23;
/// What is added to the name of the picture for its mask and for the face with closed eyes. The first one
/// is from before version 1.11.
pub(crate) const MASKS: [&str; 3] = ["_motion", "_hair", "_face"];
const SWITCH: &str = "charactermotion";

pub(crate) type Point = [f64; 2];

/// All places are in pixels of the finished picture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Eye {
    pub corners: [Point; 2],
    /// Highest point of the upper lashes.
    pub top: Point,
    /// Lowest point of the eye.
    pub bottom: Point,
    /// What they look like when it is closed, taken from the picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lashes: Option<Lashes>,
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
    /// In the middle between both legs. `None`: on a straight line from the feet to the waist.
    #[serde(default)]
    pub knees: Option<Point>,
    #[serde(default)]
    pub hips: Option<Point>,
    pub waist: Point,
    /// Middle of the rib cage and half of its width.
    pub chest: Point,
    pub width: f64,
    /// Where the line across it points to, in radians. `None`: at a right angle to the spine.
    #[serde(default)]
    pub angle: Option<f64>,
    pub neck: Point,
    /// Where the neck meets the head, for one that leans to a side. `None`: it is as straight as the body.
    #[serde(default)]
    pub head: Option<Point>,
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
    /// If the picture cuts through the character at its left, upper, right and lower edge. Found when saving.
    #[serde(default)]
    pub cut: Option<[bool; 4]>,
}

/// Where a point of one picture is on another one of the same pose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Alignment {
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
    pub(crate) fn of_shapes(old: &RgbaImage, new: &RgbaImage) -> Option<Self> {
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
    pub(crate) fn axes(&self) -> (f64, Point, Point) {
        let line = minus(self.corners[1], self.corners[0]);
        let width = length(line).max(1.0);
        let right = [line[0] / width, line[1] / width];
        (width, right, [-right[1], right[0]])
    }
    /// How far down a lid is at a part of the way between the corners. Both are arches from corner to corner
    /// like in the effect, `lid` is the highest or the lowest point.
    pub(crate) fn depth(&self, lid: Point, along: f64) -> f64 {
        let (width, right, down) = self.axes();
        let from = minus(lid, self.corners[0]);
        let top = (dot(from, right) / width).clamp(0.2, 0.8);
        let away = (along - top) / if along < top { top } else { 1.0 - top };
        dot(from, down) * (1.0 - away * away).max(0.0)
    }
    /// The upper and the lower lid from the first corner to the second one. `height` makes them higher.
    pub(crate) fn lids(&self, height: f64) -> [Vec<Point>; 2] {
        let (width, right, down) = self.axes();
        [self.top, self.bottom].map(|lid| {
            let point = |n: f64| {
                let depth = self.depth(lid, n) * height;
                [0, 1].map(|i| self.corners[0][i] + right[i] * n * width + down[i] * depth)
            };
            (0..=20).map(|i| point(f64::from(i) / 20.0)).collect()
        })
    }
    /// The effect expects the corners so that the lower lid is below the line through them.
    fn sorted(mut self) -> Self {
        let (_, _, down) = self.axes();
        if dot(minus(self.bottom, self.top), down) < 0.0 {
            self.corners.reverse();
        }
        self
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
    /// Brings everything into the range the effect knows and takes the lashes from the picture.
    fn fitted(mut self, picture: &RgbaImage, hair: &GrayImage) -> Self {
        let speed = |n: f64| n.clamp(0.3, 3.0);
        for part in [&mut self.sway, &mut self.legs, &mut self.breathing] {
            *part = Part { strength: part.strength.clamp(0.0, 2.0), speed: speed(part.speed) };
        }
        let Blink { speed: fast, pause, lash } = self.blink;
        self.blink = Blink { speed: speed(fast), pause: speed(pause), lash: lash.clamp(0.1, 0.8) };
        self.width = self.width.max(1.0);
        self.angle = self.angle.filter(|a| a.is_finite());
        if let Some(hair) = &mut self.hair {
            hair.strength = hair.strength.clamp(0.0, 2.0);
            hair.waves = hair.waves.clamp(0.0, 2.0);
            hair.speed = speed(hair.speed);
            hair.length = hair.length.max(1.0);
        }
        self.eyes.truncate(2);
        self.eyes = self.eyes.into_iter().map(Eye::sorted).collect();
        if let Some((_, lashes)) = self.closed(picture, hair) {
            for (eye, lashes) in self.eyes.iter_mut().zip(lashes) {
                eye.lashes = Some(lashes);
            }
        }
        self.cut = Some(self.cut_edges(picture));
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
        for p in [&mut self.neck, &mut self.chest, &mut self.waist].into_iter().chain(&mut self.head).chain(&mut self.hips) {
            let there = align::find(&old, &new, head, *p, torso * 0.35, torso * 0.1, 0.0);
            *p = there.unwrap_or(head).apply(*p);
        }
        self.feet = way.apply(self.feet);
        self.knees = self.knees.map(|p| way.apply(p));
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

    /// The direction of the line across the chest.
    pub(crate) fn across(&self) -> Point {
        let spine = minus(self.neck, self.waist).map(|n| n / self.torso());
        self.angle.map_or([-spine[1], spine[0]], |a| [a.cos(), a.sin()])
    }
    /// Knees and hips.
    fn joints(&self) -> [Point; 2] {
        let on = |end: Point, part: f64| [0, 1].map(|i| self.feet[i] + (end[i] - self.feet[i]) * part);
        let hips = self.hips.unwrap_or_else(|| on(self.waist, 0.88));
        [self.knees.unwrap_or_else(|| on(hips, 0.57)), hips]
    }
    /// Saved by an older version of this program, so something that is taken from the picture is missing.
    fn is_older(&self) -> bool {
        self.cut.is_none() || self.eyes.iter().any(|e| e.lashes.is_none())
    }
    fn torso(&self) -> f64 {
        length(minus(self.neck, self.waist)).max(1.0)
    }
    /// An elbow only touches the edge, a cut goes along it for a while.
    fn cut_edges(&self, picture: &RgbaImage) -> [bool; 4] {
        let (w, h) = picture.dimensions();
        let long = |line: Vec<(u32, u32)>| {
            line.into_iter().filter(|(x, y)| picture.get_pixel(*x, *y).0[3] > 128).count() as f64 > self.torso() * 0.08
        };
        let (upright, flat) = (|x| (0..h).map(|y| (x, y)).collect(), |y| (0..w).map(|x| (x, y)).collect());
        [long(upright(0)), long(flat(0)), long(upright(w - 1)), long(flat(h - 1))]
    }
    /// The empty edge around the picture in the wallpaper, in pixels.
    fn room(&self) -> u32 {
        (self.torso() * ROOM).ceil() as u32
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
        put("room".into(), self.room().into());
        put("cut".into(), text(&self.cut.unwrap_or_default().map(|c| if c { 1.0 } else { 0.0 })).into());
        put("legs".into(), pair(self.feet, self.waist).into());
        let [knees, hips] = self.joints();
        put("joints".into(), pair(knees, hips).into());
        put("chest".into(), pair(self.chest, self.neck).into());
        put("head".into(), text(&self.head.unwrap_or(self.neck)).into());
        put("width".into(), self.width.into());
        put("across".into(), text(&self.across()).into());
        put("hair".into(), text(&[top[0], top[1], long]).into());
        put("strength".into(), text(&[self.sway.strength, self.breathing.strength, loose, waves]).into());
        put("lower".into(), self.legs.strength.into());
        put("lash".into(), self.blink.lash.into());
        let face = if self.eyes.is_empty() { [0, 0, 1, 1] } else { lids::area(&self.eyes, size) };
        put("face".into(), text(&face.map(f64::from)).into());
        for i in 0..2 {
            let eye = self.eyes.get(i);
            let (corners, lids) = eye.map_or_else(
                || (text(&[0.0; 4]), text(&[0.0; 4])),
                |e| (pair(e.corners[0], e.corners[1]), pair(e.top, e.bottom)),
            );
            put(format!("corners{}", i + 1), corners.into());
            put(format!("lids{}", i + 1), lids.into());
            let lashes = eye.and_then(|e| e.lashes).unwrap_or(Lashes { color: [0.0; 3], ends: [0.0; 4] });
            put(format!("ink{}", i + 1), text(&lashes.color).into());
            put(format!("ends{}", i + 1), text(&lashes.ends).into());
        }
        Value::Object(all)
    }

    /// The part of the picture around the eyes without them, and the closed lashes. `None` without eyes.
    pub fn closed(&self, picture: &RgbaImage, hair: &GrayImage) -> Option<(RgbaImage, Vec<Lashes>)> {
        if self.eyes.is_empty() {
            return None;
        }
        let area = lids::area(&self.eyes, picture.dimensions().into());
        let part = RgbaImage::from_fn(area[2], area[3], |x, y| {
            let (x, y) = (x + area[0], y + area[1]);
            let mut pixel = *picture.get_pixel(x, y);
            let on = |n: u32, size: u32, all: u32| (u64::from(n) * u64::from(size) / u64::from(all)) as u32;
            let hair = hair.get_pixel(on(x, hair.width(), picture.width()), on(y, hair.height(), picture.height())).0[0];
            pixel.0[3] = pixel.0[3].min(255 - hair);
            pixel
        });
        Some(lids::close(&part, area, &self.eyes))
    }

    /// What the effect reads. Hair that hangs free takes the empty space around it along, so that its tips
    /// keep their shape. Next to skin and clothes only a narrow edge moves, they would be dragged along.
    fn mask(&self, hair: &GrayImage, picture: &RgbaImage) -> RgbImage {
        let blur = |image: &GrayImage, part: f64| {
            image::imageops::fast_blur(image, (self.torso() * part / f64::from(PART)).max(0.5) as f32)
        };
        let body = GrayImage::from_fn(hair.width(), hair.height(), |x, y| {
            let at = |n: u32, end: u32| (n * PART).min(end - 1);
            let alpha = picture.get_pixel(at(x, picture.width()), at(y, picture.height())).0[3];
            image::Luma([(u32::from(alpha) * u32::from(255 - hair.get_pixel(x, y).0[0]) / 255) as u8])
        });
        let (soft, free, near) = (blur(hair, SOFT), blur(hair, FREE), blur(&body, HOLD));
        RgbImage::from_fn(hair.width(), hair.height(), |x, y| {
            let part = |image: &GrayImage, times: f32| (f32::from(image.get_pixel(x, y).0[0]) / 255.0 * times).min(1.0);
            // Both reach a little further than the painted part
            let (soft, free, hold) = (part(&soft, 1.8), part(&free, 3.0), part(&near, 2.0));
            let moves = soft * hold + free * (1.0 - hold);
            Rgb([(moves * 255.0).round() as u8, hair.get_pixel(x, y).0[0], (hold * 255.0).round() as u8])
        })
    }
}

impl Version {
    pub(crate) fn motion_file(&self) -> PathBuf {
        self.folder.join("motion.json")
    }
    pub(crate) fn hair_file(&self) -> PathBuf {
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
    /// The painted hair as large as the picture, black if there is none.
    pub fn hair(&self) -> Result<GrayImage> {
        self.hair_in(self.info.size.into())
    }
    /// The program saves it as large as the picture, older versions in half the size.
    fn hair_in(&self, size: (u32, u32)) -> Result<GrayImage> {
        let path = self.hair_file();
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
        let saved;
        let hair = match hair {
            Some(hair) => hair,
            None => {
                saved = self.hair()?;
                &saved
            }
        };
        write(&self.motion_file(), &motion.fitted(&self.uncovered()?, hair))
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
        self.asset() + MASKS[1]
    }
    fn face_asset(&self) -> String {
        self.asset() + MASKS[2]
    }
    /// The picture in the wallpaper. A cigarette that was cut out of it is a layer of its own.
    fn shown_picture(&self) -> Result<PathBuf> {
        Ok(if self.cigarette()?.is_some() { self.step("5_no-cigarette.png") } else { self.picture() })
    }
    /// The finished picture without what can be taken off: so nothing hides the eyes and the hair.
    pub fn uncovered(&self) -> Result<RgbaImage> {
        self.bare(cutout::open(&self.picture())?)
    }
    /// The empty edge its picture has in the wallpaper.
    pub(crate) fn room(&self) -> Result<u32> {
        Ok(self.moving()?.map_or(0, |m| m.room()))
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

    /// The picture in the wallpaper's folder, with its mask and the effect if it moves.
    pub(crate) fn put_motion(&self, v: &Version) -> Result<()> {
        for mask in MASKS {
            self.remove_asset(&(v.asset() + mask))?;
        }
        self.put_accessories(v)?;
        let shown = v.shown_picture()?;
        let Some(mut motion) = v.moving()? else {
            return if v.info.accessories.iter().any(|a| a.drawn) {
                self.put_asset_image(&v.asset(), &v.bare(cutout::open(&shown)?)?)
            } else {
                self.put_asset(&v.asset(), &shown)
            };
        };
        if motion.is_older() {
            // Saved by an older version of this program
            v.write_motion(motion.clone(), None)?;
            motion = v.moving()?.unwrap_or(motion);
        }
        let picture = v.bare(cutout::open(&shown)?)?;
        let room = motion.room();
        let mut larger = RgbaImage::new(picture.width() + 2 * room, picture.height() + 2 * room);
        image::imageops::replace(&mut larger, &picture, room.into(), room.into());
        self.put_asset_image(&v.asset(), &larger)?;
        self.put_texture(&v.mask_asset(), &motion.mask(&v.hair_in(v.mask_size())?, &picture).into())?;
        if let Some((face, _)) = motion.closed(&picture, &v.hair()?) {
            self.put_texture(&v.face_asset(), &face.into())?;
        }
        self.put_motion_effect()
    }

    /// Wallpapers from before version 1.11 have pictures without an empty edge and other masks, and from
    /// before 1.13 only some colors for the closed eyes.
    pub(crate) fn renew_motions(&self, w: &Wallpaper, versions: &[Version]) -> Result<()> {
        for v in versions.iter().filter(|v| w.layer(v).is_some()) {
            if v.moving()?.is_some_and(|m| {
                let face = m.eyes.is_empty() || self.has_asset(&v.face_asset());
                m.is_older() || !face || !self.has_asset(&v.mask_asset())
            }) {
                self.put_motion(v)?;
            }
        }
        Ok(())
    }

    /// The effect itself. Written again with every change, so that wallpapers get the newest one.
    pub(crate) fn put_motion_effect(&self) -> Result<()> {
        put_effect_files(&self.wallpaper(), "character_motion", EFFECT_NAME, FRAGMENT, VERTEX)
    }
    /// After the picture was changed: the face around the eyes may look different now.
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
        let pose = |key: &str| key.rsplit_once('/').map(|(pose, _)| pose.to_owned());
        for other in self.versions()?.iter().filter(|o| o.key != v.key && pose(&o.key) == pose(&v.key)) {
            if let Some(found) = self.motion_like(v, other)? {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    /// The same from one certain version. `None` if that does not move, or if nothing on this picture looks like it.
    pub(crate) fn motion_like(&self, v: &Version, other: &Version) -> Result<Option<(Motion, GrayImage)>> {
        let Some(motion) = other.motion()? else { return Ok(None) };
        let way = || {
            let (source, crop) = (v.info.source_size?, v.info.crop?);
            let factor = f64::from(v.info.size[0]) / (crop[2] - crop[0]) as f64;
            Alignment::new(&other.info, source, crop, factor)
        };
        // Only one of them may wear something in front of the eyes
        let (before, now) = (other.uncovered()?, v.uncovered()?);
        let Some((motion, way)) = motion.moved(way(), &before, &now) else { return Ok(None) };
        let [w, h] = v.info.size;
        Ok(Some((motion, redrawn(&other.hair()?, (w, h), |p| way.back(p)))))
    }
}

/// What was painted on one picture, for another one. `from` tells where a point of the new one was.
pub(crate) fn redrawn(old: &GrayImage, (w, h): (u32, u32), from: impl Fn(Point) -> Point) -> GrayImage {
    GrayImage::from_fn(w, h, |x, y| {
        let [x, y] = from([x, y].map(|n| f64::from(n) + 0.5)).map(|n| (n - 0.5) as f32);
        let inside = x > -0.5 && y > -0.5 && x < old.width() as f32 - 0.5 && y < old.height() as f32 - 0.5;
        let at = |n: f32, end: u32| n.clamp(0.0, end as f32 - 1.0);
        let pixel = inside.then(|| image::imageops::interpolate_bilinear(old, at(x, old.width()), at(y, old.height())));
        pixel.flatten().unwrap_or(image::Luma([0]))
    })
}

/// Name and text of the settings in Wallpaper Engine. They change what was set in this program, 1 leaves
/// it as it is. The sliders belong to a switch. Wallpaper Engine has no categories inside of others, and
/// all of them at once are a long list: "Fine-tune" chooses whose sliders are shown.
const SETTINGS: [(&str, &str, Option<&str>); 19] = [
    (SWITCH, "Character motion", None),
    ("motionblink", "Blinking", None),
    ("motionhair", "Hair in the wind", None),
    ("motionsway", "Body sway", None),
    ("motionlegs", "Legs and hips", None),
    ("motionbreathing", "Breathing", None),
    (RHYTHM, "Body rhythm", None),
    (FINE_TUNE, "Fine-tune", None),
    ("motionblinkspeed", "Blink speed", Some("motionblink")),
    ("motionblinkpause", "Time between blinks", Some("motionblink")),
    ("motionhairstrength", "Hair strength", Some("motionhair")),
    ("motionhairwaves", "Hair waves", Some("motionhair")),
    ("motionhairspeed", "Hair speed", Some("motionhair")),
    ("motionswaystrength", "Sway strength", Some("motionsway")),
    ("motionswayspeed", "Sway speed", Some("motionsway")),
    ("motionlegsstrength", "Legs and hips strength", Some("motionlegs")),
    ("motionlegsspeed", "Legs and hips speed", Some("motionlegs")),
    ("motionbreathingstrength", "Breathing strength", Some("motionbreathing")),
    ("motionbreathingspeed", "Breathing speed", Some("motionbreathing")),
];
const GROUP: &str = "groupcharactermotion";
const RHYTHM: &str = "motionrhythm";
const FINE_TUNE: &str = "motionfinetune";

impl Wallpaper {
    /// Gives every version its effect, or takes it out, and shows the settings if anything moves.
    pub(crate) fn motions(&mut self, versions: &[Version]) -> Result<()> {
        let mut table = Map::new();
        let mut moving = Vec::new();
        for v in versions {
            let Some(layer) = self.layer(v) else { continue };
            let motion = v.moving()?;
            let room = motion.as_ref().map_or(0, Motion::room);
            let size = v.info.size.map(|n| f64::from(n + 2 * room));
            self.objects_mut()[layer]["size"] = format!("{:.5} {:.5}", size[0], size[1]).into();
            self.put_effect(layer, v, motion.as_ref());
            self.put_cigarette_script(v, motion.is_some());
            let Some(motion) = motion else { continue };
            moving.push(v.value());
            let mut entry = json!({ "speeds": {
                "sway": motion.sway.speed, "legs": motion.legs.speed, "breathing": motion.breathing.speed, "blink": motion.blink.speed,
                "pause": motion.blink.pause, "hair": motion.hair.as_ref().map_or(1.0, |h| h.speed),
            }});
            if let (Some(at), Ok(place)) = (v.mouth()?, self.place_of(v)) {
                let [knees, hips] = motion.joints();
                entry["mouth"] = json!({
                    "at": at, "scale": place.scale, "feet": motion.feet, "knees": knees, "hips": hips, "waist": motion.waist, "chest": motion.chest,
                    "neck": motion.neck, "head": motion.head.unwrap_or(motion.neck), "width": motion.width, "across": motion.across(), "sway": motion.sway.strength,
                    "legs": motion.legs.strength,
                    "breathing": motion.breathing.strength,
                });
            }
            let covering = v.covering(&motion.eyes)?;
            if !covering.is_empty() {
                entry["covered"] = covering.into_iter().map(|id| accessories::setting(v, id)).collect();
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
        self.motion_settings(&moving, count, versions);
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
        let mut textures = vec![Value::Null, v.mask_asset().into()];
        if !motion.eyes.is_empty() {
            textures.push(v.face_asset().into());
        }
        let effect = json!({
            "file": EFFECT, "id": id(&old_effect, ids[0]), "name": EFFECT_NAME,
            "passes": [{
                "constantshadervalues": motion.constants(v.info.size), "id": id(&old_effect["passes"][0], ids[1]),
                "textures": textures,
            }],
            // Not the switch: without an effect Wallpaper Engine draws the picture from smaller copies of it,
            // which looks blurred. The script stops the motion instead
            "visible": true,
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
    fn motion_settings(&mut self, moving: &[String], all: usize, versions: &[Version]) {
        let Some(at) = self.room_for_motion(!moving.is_empty()) else { return };
        let Some(properties) = self.project["general"]["properties"].as_object_mut() else { return };
        let chosen: Vec<String> = moving.iter().map(|id| when(versions, id)).collect();
        let chosen = (moving.len() < all).then(|| or_changing(&chosen.join(" || ")));
        properties.entry(GROUP).or_insert_with(|| json!({
            "index": 0, "open": false, "order": at, "text": "Character Motion", "type": "group", "value": "",
        }));
        let arranged = properties.contains_key(FINE_TUNE);
        let mut before = at;
        for (name, text, switch) in &SETTINGS {
            if !properties.contains_key(*name) {
                make_room(properties, before + 1);
            }
            let setting = properties.entry(*name).or_insert_with(|| {
                let order = before + 1;
                let option = |label: &str, value: &str| json!({ "label": label, "value": value });
                if *name == FINE_TUNE {
                    let parts = SETTINGS.iter().filter(|(part, ..)| SETTINGS.iter().any(|s| s.2 == Some(*part)));
                    let mut options = vec![option("Nothing", "none")];
                    options.extend(parts.map(|(part, text, _)| option(text, part)));
                    json!({
                        "index": 0, "options": options, "order": order, "text": text, "type": "combo", "value": "none",
                    })
                } else if *name == RHYTHM {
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
            needs.extend(switch.map(|s| format!("{FINE_TUNE}.value == '{s}'")));
            if needs.is_empty() {
                if let Some(setting) = setting.as_object_mut() {
                    setting.shift_remove("condition");
                }
            } else {
                setting["condition"] = needs.join(" && ").into();
            }
        }
        if !arranged {
            // Up to version 1.10 the sliders were below their switches
            let mut places: Vec<i64> = SETTINGS.iter().map(|s| order(&properties[s.0])).collect();
            places.sort_unstable();
            for ((name, ..), place) in SETTINGS.iter().zip(places) {
                properties[*name]["order"] = place.into();
            }
        }
    }

    /// Where the category starts: after the one of the characters. Takes the settings out if nothing moves.
    fn room_for_motion(&mut self, moves: bool) -> Option<i64> {
        let properties = self.project["general"]["properties"].as_object_mut()?;
        if !moves {
            properties.retain(|name, _| name != GROUP && !SETTINGS.iter().any(|s| s.0 == name));
            return None;
        }
        if let Some(group) = properties.get(GROUP) {
            return Some(order(group));
        }
        let before = properties.get(WHO).map(order)?;
        let next = properties.values().filter(|p| p["type"] == "group").map(order).filter(|n| *n > before).min();
        let at = next.unwrap_or_else(|| properties.values().map(order).max().unwrap_or(before) + 1);
        make_room(properties, at);
        Some(at)
    }
}

/// Every setting of the category "Character Motion", not the category itself.
pub(crate) fn is_setting(name: &str) -> bool {
    SETTINGS.iter().any(|s| s.0 == name)
}

/// Writes an effect that this program made: `folder` is its name in the files.
pub(crate) fn put_effect_files(wallpaper: &Path, folder: &str, name: &str, fragment: &str, vertex: &str) -> Result<()> {
    let effect = format!("effects/{folder}/effect.json");
    let material = format!("materials/effects/{folder}.json");
    let shaders = [(format!("shaders/effects/{folder}.frag"), fragment), (format!("shaders/effects/{folder}.vert"), vertex)];
    for file in [&effect, &material, &shaders[0].0] {
        let parent = wallpaper.join(file).parent().map(PathBuf::from).unwrap_or_default();
        fs::create_dir_all(&parent).at(&parent)?;
    }
    for (file, text) in &shaders {
        let path = wallpaper.join(file);
        fs::write(&path, text.replace("\r\n", "\n")).at(&path)?;
    }
    write(&wallpaper.join(&material), &json!({ "passes": [{
        "blending": "normal", "cullmode": "nocull", "depthtest": "disabled", "depthwrite": "disabled",
        "shader": format!("effects/{folder}"),
    }]}))?;
    write(&wallpaper.join(effect), &json!({
        "version": 1, "replacementkey": folder, "name": name, "description": "",
        "group": "animate", "passes": [{ "material": material }],
        "dependencies": [material, shaders[0].0, shaders[1].0],
    }))
}

/// Everything from this place on moves down by one.
pub(crate) fn make_room(properties: &mut Map<String, Value>, at: i64) {
    for (_, p) in properties.iter_mut().filter(|(_, p)| order(p) >= at) {
        p["order"] = (order(p) + 1).into();
    }
}


#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::project::{NewVersion, Place};
    use crate::templates::Start;
    use image::{Luma, Rgba};

    pub(crate) fn motion() -> Motion {
        // The corners are given from right to left
        let eye = Eye { corners: [[60.0, 30.0], [40.0, 30.0]], top: [50.0, 26.0], bottom: [50.0, 34.0], lashes: None };
        Motion {
            on: true, feet: [50.0, 200.0], knees: None, hips: None, waist: [50.0, 100.0], chest: [50.0, 80.0], width: 20.0, angle: None, neck: [50.0, 60.0], head: None,
            sway: Part { strength: 1.0, speed: 1.0 }, legs: Part { strength: 0.5, speed: 1.0 }, breathing: Part { strength: 9.0, speed: 0.5 }, steady: false, hair: Some(Hair { top: [50.0, 10.0], length: 40.0, strength: 1.0, waves: 1.0, speed: 1.5 }),
            eyes: vec![eye], blink: Blink { speed: 1.0, pause: 2.0, lash: 0.4 }, cut: None,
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
        // Blue above the eye, red below
        let plain = |w, h, split| RgbImage::from_fn(w, h, |_, y| if y < split { Rgb([0, 0, 255]) } else { Rgb([255, 0, 0]) });
        let place = Place { x: 900.0, y: 500.0, scale: 0.5 };
        let add = |pose: &str, version: &str, plain: &RgbImage, crop: [i64; 4]| {
            let alpha = GrayImage::from_pixel(plain.width(), plain.height(), Luma([255]));
            let [x, y] = [f64::from(plain.width()) * 0.5, f64::from(plain.height()) * 0.17];
            let cigarette = items::Item {
                kind: items::CIGARETTE.into(), x, y, length: 5.0, angle: 30.0, thickness: 1.0, on: false,
            };
            p.add(&NewVersion {
                character: "Alice", pose, version, label: version, source: &source, source_size: [100, 200],
                enlarged: Some(&source), plain, alpha: &alpha, crop, tip: None, items: vec![cigarette], limit: None, place,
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
        assert!(saved.eyes[0].lashes.is_some());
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
        assert_eq!(pass["textures"], json!([null, "characters/alice/standing_original_hair", "characters/alice/standing_original_face"]));
        assert_eq!(pass["constantshadervalues"]["legs"], "50.00000 200.00000 50.00000 100.00000");
        assert_eq!(pass["constantshadervalues"]["lower"], 0.5);
        // The part of the picture that changes when the eyes close
        let face = p.wallpaper().join("materials/characters/alice/standing_original_face.png");
        assert_eq!(pass["constantshadervalues"]["face"], "22.00000 8.00000 56.00000 44.00000");
        assert_eq!(image::image_dimensions(&face).unwrap(), (56, 44));
        // Off must look like a still moment, not like another picture: the switch is not in the effect
        assert_eq!(first_effect[0]["visible"], true);
        assert_eq!(pass["constantshadervalues"]["corners2"], "0.00000 0.00000 0.00000 0.00000");
        assert!(effect(&w, &sitting).is_none());
        let group = w.group_mut().unwrap()["angles"].clone();
        assert_eq!(group["value"], before);
        let script = group["script"].as_str().unwrap();
        assert!(script.contains("CHARACTERS = {\"1\":{\"speeds\":{\"sway\":1.0,\"legs\":1.0,\"breathing\":0.5,\"blink\":1.0,\"pause\":2.0,\"hair\":1.5},\"mouth\":{\"at\":[50.0,34.0]") && script.contains("\nfunction createMotion()"));
        assert!(!script.contains("#include") && !script.contains("%s"));
        let mask = image::open(p.wallpaper().join("materials/characters/alice/standing_original_hair.png")).unwrap();
        let mask = mask.into_rgb8();
        // The picture has an empty edge, so that nothing is cut off when it moves
        let layer_size = |w: &Wallpaper| w.objects()[w.layer(&first).unwrap()]["size"].clone();
        let picture = p.wallpaper().join("materials/characters/alice/standing_original.png");
        assert_eq!(image::image_dimensions(&picture).unwrap(), (120, 220));
        assert_eq!(layer_size(&w), "120.00000 220.00000");
        assert_eq!(first.motion().unwrap().unwrap().cut, Some([true; 4]));
        // A wallpaper of version 1.10 gets it with the next change
        fs::remove_file(p.wallpaper().join("materials/characters/alice/standing_original_hair.png")).unwrap();
        p.put_asset(&first.asset(), &first.picture()).unwrap();
        p.save(&mut w).unwrap();
        w = p.load().unwrap();
        assert_eq!(image::image_dimensions(&picture).unwrap(), (120, 220));
        // One of version 1.12 has only some colors for the lid, the face is made from the picture again
        fs::remove_file(&face).unwrap();
        let mut old: Value = read(&file).unwrap();
        old["eyes"][0].as_object_mut().unwrap().shift_remove("lashes");
        old.as_object_mut().unwrap().shift_remove("head");
        fs::write(&file, old.to_string()).unwrap();
        p.save(&mut w).unwrap();
        w = p.load().unwrap();
        assert_eq!(first.motion().unwrap().unwrap().eyes[0].lashes, saved.eyes[0].lashes);
        assert!(face.exists());
        // Without a point of its own the head is where the neck is, so it turns as before
        let shown = |m: &Motion| m.constants([100, 200])["head"].clone();
        let bent = Motion { head: Some([60.0, 45.0]), ..first.motion().unwrap().unwrap() };
        assert_eq!((shown(&first.motion().unwrap().unwrap()), shown(&bent)), ("50.00000 60.00000".into(), "60.00000 45.00000".into()));
        // Without points of their own the knees and the hips are on the line, so it stays straight
        let joints = |m: &Motion| m.constants([100, 200])["joints"].clone();
        assert_eq!(joints(&bent), "50.00000 149.84000 50.00000 112.00000");
        let bent = Motion { knees: Some([60.0, 150.0]), hips: Some([45.0, 110.0]), ..bent };
        assert_eq!(joints(&bent), "60.00000 150.00000 45.00000 110.00000");
        // The line across the chest is at a right angle to the spine until it gets its own direction
        assert_eq!(first.motion().unwrap().unwrap().across(), [1.0, 0.0]);
        let tilted = Motion { angle: Some(0.5), ..first.motion().unwrap().unwrap() };
        assert_eq!(tilted.across(), [0.5_f64.cos(), 0.5_f64.sin()]);
        assert_eq!(tilted.constants([100, 200])["across"], "0.87758 0.47943");
        assert!(mask.get_pixel(5, 50).0[..2] == [255, 255] && mask.get_pixel(40, 50).0[..2] == [0, 0]);
        for file in [EFFECT, "materials/effects/character_motion.json", "shaders/effects/character_motion.frag"] {
            assert!(p.wallpaper().join(file).exists(), "{file}");
        }

        // The settings are in one category and only shown for the character that moves
        let names: Vec<_> = [GROUP].into_iter().chain(SETTINGS.map(|s| s.0)).collect();
        assert_eq!(settings(&w), names);
        let condition = |w: &Wallpaper, name: &str| w.project["general"]["properties"][name]["condition"].clone();
        assert_eq!(
            condition(&w, SWITCH),
            "!removecharacter.value && (charactername.value == 'alice' && pose_alice.value == 'standing' || characterchange.value != 'off')",
        );
        assert_eq!(
            condition(&w, "motionhairstrength"),
            "!removecharacter.value && (charactername.value == 'alice' && pose_alice.value == 'standing' || characterchange.value != 'off') && charactermotion.value && motionfinetune.value == 'motionhair'",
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
        // One of 1.10: no "Fine-tune", and the sliders below their switches
        let properties = w.project["general"]["properties"].as_object_mut().unwrap();
        properties.shift_remove(FINE_TUNE);
        let (switch, slider) = (order(&properties["motionhair"]), order(&properties["motionhairstrength"]));
        properties["motionhair"]["order"] = slider.into();
        properties["motionhairstrength"]["order"] = switch.into();
        p.save(&mut w).unwrap();
        w = p.load().unwrap();
        assert_eq!(settings(&w), names);
        let at = |name: &str| order(&w.project["general"]["properties"][name]);
        assert_eq!(at(FINE_TUNE), at(RHYTHM) + 1);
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
        assert_eq!(hair.dimensions(), (160, 400));
        assert!(hair.get_pixel(10, 180).0 == [255] && hair.get_pixel(30, 180).0 == [0]);
        let w = p.load().unwrap();
        assert_eq!(
            condition(&w, SWITCH),
            "!removecharacter.value && (charactername.value == 'alice' && pose_alice.value == 'standing' && version_alice__standing.value == '1' || charactername.value == 'alice' && pose_alice.value == 'standing' && version_alice__standing.value == '3' || characterchange.value != 'off')",
        );
        assert!(add("Lying", "Original", &plain(100, 200, 30), [0, 0, 100, 200]).motion().unwrap().is_none());

        // Another picture: the points stay, the lashes are taken from the new one
        let green = RgbaImage::from_pixel(100, 200, Rgba([0, 255, 0, 255]));
        p.edit(&first.key, Some(&green), None, Vec::new(), None).unwrap();
        let after = first.motion().unwrap().unwrap();
        assert_eq!((after.neck, after.eyes[0].lashes.map(|l| l.color)), (saved.neck, Some([0.0, 1.0, 0.0])));

        // Off again: nothing is left in the wallpaper, but it can be turned on again
        p.remove(&red.key).unwrap();
        p.save_motion(&first.key, Motion { on: false, ..after.clone() }, &hair_before).unwrap();
        let mut w = p.load().unwrap();
        assert!(settings(&w).is_empty() && effect(&w, &first).is_none());
        assert_eq!(w.group_mut().unwrap()["angles"], before);
        assert_eq!(first.motion().unwrap(), Some(Motion { on: false, ..after }));
        assert_eq!(first.hair_in((50, 100)).unwrap(), hair_before);
        assert_eq!(first.hair().unwrap().dimensions(), (100, 200));
        assert!(!p.wallpaper().join("materials/characters/alice/standing_original_hair.png").exists() && !face.exists());
        assert_eq!(image::image_dimensions(&picture).unwrap(), (100, 200));
        assert_eq!(layer_size(&p.load().unwrap()), "100.00000 200.00000");
    }
}
