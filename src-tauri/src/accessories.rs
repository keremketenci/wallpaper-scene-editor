//! Things a character wears that can be taken off, such as a blindfold. One picture cannot show what is
//! behind them, so two pictures of the same pose are compared: one with it and one without. Where they
//! differ is cut out of both. The wallpaper has the picture without all of them, and each one is an effect
//! that puts it on again, before the character moves, so that it bends together with the hair and the face.

mod copy;
mod effect;
mod redo;
mod second;
mod things;

use std::path::PathBuf;

use image::imageops;
use image::{GrayImage, Luma, Rgba, RgbaImage};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::align::{self, Shades};
use crate::cutout;
use crate::mask;
use crate::motion::{Alignment, Eye, dot, length, minus};
use crate::problem::Result;
use crate::project::Version;

pub(crate) use effect::{EFFECT, HEADING, setting};
pub use redo::{Made, Painted, Reopened, Source};

type Point = [f64; 2];

/// One of them, in `info.json` of a version. Its pictures are in the folder `accessories`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Accessory {
    pub id: u32,
    pub name: String,
    /// Worn, until that is changed in Wallpaper Engine.
    pub on: bool,
    /// Left, top, width and height of the part of the picture.
    pub area: [u32; 4],
    /// Put somewhere else, in pixels of the picture.
    #[serde(default)]
    pub moved: Point,
    #[serde(default = "one")]
    pub scale: f64,
    /// The picture of the version was drawn with it.
    pub drawn: bool,
    /// It cannot be taken off, only its color can be changed. Only from an older version of this program.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fixed: bool,
    /// Set if it can have another color. Only from an older version of this program, which could add that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paint: Option<Paint>,
    /// What it was cut out of, to do that again. Missing if it was added by an older version of this program.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made: Option<Made>,
    /// Those with a higher number lie over the others, with the same one it is the one that was added later. The
    /// list itself keeps its order: what the picture was drawn with has to be taken off in it.
    #[serde(default, skip_serializing_if = "is_lowest")]
    pub layer: u32,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_lowest(layer: &u32) -> bool {
    *layer == 0
}

fn one() -> f64 {
    1.0
}

/// Another color for something that is drawn in shades of one color, such as gold.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Paint {
    /// The color it was drawn in. With this one it looks as it was drawn.
    pub own: [u8; 3],
    /// The one it has, until that is changed in Wallpaper Engine.
    pub color: [u8; 3],
}

/// How light a color is, from 0 to 255.
fn light(c: [f64; 3]) -> f64 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

impl Paint {
    /// What becomes of a color. Shadows stay shadows and what shines still shines. `accessory.frag` and
    /// `recolor` in accessories.ts do the same.
    fn over(&self, c: [f64; 3]) -> [f64; 3] {
        let [own, color] = [self.own, self.color].map(|c| c.map(f64::from));
        let far = (0..3).map(|i| (own[i] - color[i]).abs()).fold(0.0, f64::max);
        let change = ((far - 2.0) / 14.0).clamp(0.0, 1.0);
        let (now, middle) = (light(c), light(own).clamp(40.0, 215.0));
        [0, 1, 2].map(|i| {
            let new = if now < middle {
                color[i] * now / middle
            } else {
                color[i] + (255.0 - color[i]) * (now - middle) / (255.0 - middle) * 0.8
            };
            c[i] + (new - c[i]) * change
        })
    }
}

/// A part of a picture. The left half is what it looks like. The right half says where it is, in red, and
/// what can have another color, in green, for those of older versions. The effect uses the same picture.
#[derive(Clone)]
pub struct Patch(pub RgbaImage);

impl Patch {
    fn new(picture: &RgbaImage, part: &GrayImage, [left, top, w, h]: [u32; 4]) -> Self {
        Self(RgbaImage::from_fn(2 * w, h, |x, y| {
            if x < w {
                *picture.get_pixel(left + x, top + y)
            } else {
                let Luma([v]) = *part.get_pixel(left + x - w, top + y);
                Rgba([v, 0, 0, 255])
            }
        }))
    }
    /// Color times strength, strength, how much of it counts, and how much is painted, between four pixels.
    fn sample(&self, [x, y]: Point) -> ([f64; 4], f64, f64) {
        let (w, h) = (i64::from(self.0.width() / 2), i64::from(self.0.height()));
        let (left, top) = (x.floor(), y.floor());
        let (mut color, mut part, mut painted) = ([0.0; 4], 0.0, 0.0);
        for (dx, wx) in [(0, 1.0 - (x - left)), (1, x - left)] {
            for (dy, wy) in [(0, 1.0 - (y - top)), (1, y - top)] {
                let (px, py) = (left as i64 + dx, top as i64 + dy);
                if px < 0 || py < 0 || px >= w || py >= h || wx * wy == 0.0 {
                    continue;
                }
                let Rgba(c) = *self.0.get_pixel(px as u32, py as u32);
                let a = f64::from(c[3]) / 255.0 * wx * wy;
                for i in 0..3 {
                    color[i] += f64::from(c[i]) * a;
                }
                color[3] += a;
                let there = self.0.get_pixel((px + w) as u32, py as u32);
                part += f64::from(there[0]) / 255.0 * wx * wy;
                painted += f64::from(there[1]) / 255.0 * wx * wy;
            }
        }
        (color, part, painted)
    }
    /// Puts it on a picture; `place` is where it goes, like `area`.
    fn put(&self, picture: &mut RgbaImage, place: [f64; 4], paint: Option<&Paint>) {
        let [left, top, w, h] = place;
        let (sx, sy) = (f64::from(self.0.width() / 2) / w, f64::from(self.0.height()) / h);
        let range = |from: f64, size: f64, end: u32| {
            from.floor().clamp(0.0, end.into()) as u32..(from + size).ceil().clamp(0.0, end.into()) as u32
        };
        for y in range(top, h, picture.height()) {
            for x in range(left, w, picture.width()) {
                let at = [(f64::from(x) + 0.5 - left) * sx - 0.5, (f64::from(y) + 0.5 - top) * sy - 0.5];
                let (color, part, painted) = self.sample(at);
                let paint = paint.filter(|_| painted > 0.0);
                if part <= 0.0 && paint.is_none() {
                    continue;
                }
                let under = picture.get_pixel_mut(x, y);
                let below = f64::from(under[3]) / 255.0 * (1.0 - part);
                let a = below + color[3] * part;
                let mut now = [0, 1, 2].map(|c| (f64::from(under[c]) * below + color[c] * part) / a.max(0.001));
                if let Some(paint) = paint {
                    let other = paint.over(now);
                    now = [0, 1, 2].map(|c| now[c] + (other[c] - now[c]) * painted);
                }
                for c in 0..3 {
                    under[c] = now[c].round() as u8;
                }
                under[3] = (a * 255.0).round() as u8;
            }
        }
    }
    /// Where it can have another color, for the window.
    pub fn painted(&self) -> RgbaImage {
        let w = self.0.width() / 2;
        RgbaImage::from_fn(w, self.0.height(), |x, y| Rgba([255, 255, 255, self.0.get_pixel(x + w, y)[1]]))
    }
    /// How much of the picture it takes the place of, for the window. That is more than it covers: next to it
    /// something of the picture may be gone.
    pub fn instead(&self) -> RgbaImage {
        let w = self.0.width() / 2;
        RgbaImage::from_fn(w, self.0.height(), |x, y| Rgba([255, 255, 255, self.0.get_pixel(x + w, y)[0]]))
    }
    /// To add it to the picture where `instead` was taken out, for the window.
    pub fn alone(&self) -> RgbaImage {
        let w = self.0.width() / 2;
        RgbaImage::from_fn(w, self.0.height(), |x, y| {
            let (mut color, part) = (*self.0.get_pixel(x, y), self.0.get_pixel(x + w, y)[0]);
            color[3] = (u32::from(color[3]) * u32::from(part) / 255) as u8;
            color
        })
    }
}

impl Accessory {
    /// Where it is on the picture: left, top, width and height.
    pub fn place(&self) -> [f64; 4] {
        let [left, top, w, h] = self.area.map(f64::from);
        let more = (self.scale - 1.0) / 2.0;
        [left + self.moved[0] - w * more, top + self.moved[1] - h * more, w * self.scale, h * self.scale]
    }
    /// Brings what the window sent into a useful range.
    pub fn fitted(mut self) -> Self {
        self.scale = if self.scale.is_finite() { self.scale.clamp(0.2, 5.0) } else { 1.0 };
        self.moved = self.moved.map(|n| if n.is_finite() { n.clamp(-5000.0, 5000.0) } else { 0.0 });
        self.name = self.name.trim().to_owned();
        if self.fixed {
            (self.on, self.moved, self.scale) = (true, [0.0; 2], 1.0);
        }
        self
    }
}

/// `with`: what it looks like. `without`: what is behind it, if the picture was drawn with it.
pub struct Cut {
    pub area: [u32; 4],
    pub with: Patch,
    pub without: Option<Patch>,
}

impl Version {
    pub(crate) fn accessory_file(&self, id: u32, without: bool) -> PathBuf {
        self.folder.join("accessories").join(format!("{id}_{}.png", if without { "without" } else { "with" }))
    }
    pub fn accessory(&self, id: u32) -> Result<Patch> {
        cutout::open(&self.accessory_file(id, false)).map(Patch)
    }
    /// Takes off everything that can be taken off.
    pub fn bare(&self, mut picture: RgbaImage) -> Result<RgbaImage> {
        for a in self.info.accessories.iter().filter(|a| a.drawn) {
            Patch(cutout::open(&self.accessory_file(a.id, true))?).put(&mut picture, a.area.map(f64::from), None);
        }
        Ok(picture)
    }
    /// In the order in which they are put on, the one over all others last. What only changes a color comes after
    /// them: it may be drawn on something that is put on, too.
    pub(crate) fn in_order(&self) -> impl Iterator<Item = &Accessory> {
        let mut all: Vec<_> = self.info.accessories.iter().collect();
        all.sort_by_key(|a| (a.fixed, a.layer));
        all.into_iter()
    }
    /// With the accessories for which `wears` is true.
    pub fn wearing(&self, picture: RgbaImage, wears: impl Fn(&Accessory) -> bool) -> Result<RgbaImage> {
        let mut picture = self.bare(picture)?;
        for a in self.in_order().filter(|a| a.fixed || wears(a)) {
            self.accessory(a.id)?.put(&mut picture, a.place(), a.paint.as_ref());
        }
        Ok(picture)
    }
    /// The finished picture with what is worn at first, without the items.
    pub fn worn(&self) -> Result<RgbaImage> {
        self.wearing(cutout::open(&self.picture())?, |a| a.on)
    }
    /// Those that are in front of an eye. Nobody sees it blink behind them.
    pub(crate) fn covering(&self, eyes: &[Eye]) -> Result<Vec<u32>> {
        let mut found = Vec::new();
        for a in &self.info.accessories {
            if eyes.is_empty() {
                break;
            }
            let patch = self.accessory(a.id)?;
            let [left, top, w, h] = a.place();
            let (sx, sy) = (f64::from(a.area[2]) / w, f64::from(a.area[3]) / h);
            let covers = |eye: &Eye| {
                let mut sum = 0.0;
                for i in 1..10 {
                    for j in 1..6 {
                        let along = f64::from(i) / 10.0;
                        let [upper, lower] = eye.lids(1.0).map(|lid| lid[(along * 20.0) as usize]);
                        let part = f64::from(j) / 6.0;
                        let p = [0, 1].map(|n| upper[n] + (lower[n] - upper[n]) * part);
                        let (color, there, _) = patch.sample([(p[0] - left) * sx - 0.5, (p[1] - top) * sy - 0.5]);
                        sum += color[3] * there;
                    }
                }
                sum / 45.0 > 0.4
            };
            if eyes.iter().any(covers) {
                found.push(a.id);
            }
        }
        Ok(found)
    }
}

/// Two pictures of a pose, compared. Everything has the size of the first one.
pub struct Compared {
    pub picture: RgbaImage,
    /// The other one, moved so that everything is on the same spot.
    pub other: RgbaImage,
    /// Where they differ: every part has its number from 1 on, 0 is the same.
    pub parts: GrayImage,
    /// The parts split into things, as they are on the first and on the other picture, with their edges, see
    /// things.rs.
    pub things: [Vec<u16>; 2],
}

impl Compared {
    /// Two pictures that show everything on the same spot already.
    fn aligned(picture: RgbaImage, other: RgbaImage) -> Self {
        let parts = differences(&picture, &other, [110; 3]);
        Self::of(picture, other, parts)
    }
    /// `parts`: what `differences` found.
    fn of(picture: RgbaImage, other: RgbaImage, (parts, sure): (GrayImage, GrayImage)) -> Self {
        let split = |picture| things::things(picture, &parts, &sure);
        let (own, others) = rayon::join(|| split(&picture), || split(&other));
        Self { picture, other, parts, things: [own, others] }
    }
    /// Only a part of it: left, top, width and height.
    fn part(&self, area: [u32; 4]) -> Self {
        let [left, top, w, h] = area;
        let width = self.picture.width() as usize;
        let row = |y: u32| (top + y) as usize * width + left as usize;
        let things = |all: &Vec<u16>| (0..h).flat_map(|y| &all[row(y)..row(y) + w as usize]).copied().collect();
        Self {
            picture: imageops::crop_imm(&self.picture, left, top, w, h).to_image(),
            other: imageops::crop_imm(&self.other, left, top, w, h).to_image(),
            parts: imageops::crop_imm(&self.parts, left, top, w, h).to_image(),
            things: [things(&self.things[0]), things(&self.things[1])],
        }
    }
}

/// Between two points of the grid on which spots are looked for.
const GRID: f64 = 100.0;
/// Half of the square that is looked for.
const HALF: f64 = 110.0;
/// Differences of a color from 0 to 255: surely another thing, and maybe still a part of it.
const SURE: f32 = 42.0;
const MAYBE: f32 = 18.0;
/// Up to here the same thing may have another shade.
const SHADE: f32 = 35.0;
const MOST_PARTS: usize = 250;

/// `ways`: where the first picture could be on the other one; the best one is used. `dark`: the color of the
/// background if the other picture still has one that cannot be told from black lines.
pub fn compare(picture: RgbaImage, other: &RgbaImage, ways: &[Alignment], dark: Option<[u8; 3]>) -> Compared {
    let back = dark.unwrap_or([110; 3]);
    let mut other = field(&picture, other, ways, back).redraw(picture.dimensions(), other);
    let parts = differences(&picture, &other, back);
    if dark.is_some() {
        for (to, from) in other.pixels_mut().zip(picture.pixels()) {
            to[3] = from[3];
        }
    }
    Compared::of(picture, other, parts)
}

/// `back`: the color of the background that both get.
fn field(picture: &RgbaImage, other: &RgbaImage, ways: &[Alignment], back: [u8; 3]) -> Field {
    let (a, b) = (Shades::on(picture, back), Shades::on(other, back));
    let whole = Alignment { scale: f64::from(other.height()) / f64::from(picture.height()), offset: [0.0; 2] };
    let mut ways: Vec<_> = ways.to_vec();
    if ways.is_empty() {
        ways.push(whole);
    }
    let size = [picture.width(), picture.height()].map(f64::from);
    let unlike = |way: &Alignment| align::unlikeness(&a, &b, *way, size);
    let way = ways.into_iter().min_by(|x, y| unlike(x).total_cmp(&unlike(y))).unwrap_or(whole);
    Field::new(picture, &a, &b, way)
}

/// Spots with the way that each one went. Other clothes also look alike somewhere, but not all at the place
/// where one larger or smaller picture would have them: only the largest group that agrees stays.
fn agreeing(found: &[(Point, Point)]) -> Vec<(Point, Point)> {
    let mut best: (usize, Vec<(Point, Point)>) = (0, Vec::new());
    for (i, (p, a)) in found.iter().enumerate() {
        for (q, b) in &found[i + 1..] {
            let line = minus(*q, *p);
            let long = dot(line, line);
            // Next to each other they tell nothing about the size
            if long < (1.4 * GRID).powi(2) {
                continue;
            }
            let grows = dot(minus(*b, *a), line) / long;
            if grows.abs() > 0.08 {
                continue;
            }
            let off = |(r, way): &(Point, Point)| length(minus(*way, [0, 1].map(|n| a[n] + (r[n] - p[n]) * grows)));
            let close = found.iter().filter(|f| off(f) < 4.0).count();
            if close > best.0 {
                best = (close, found.iter().filter(|f| off(f) < 12.0).copied().collect());
            }
        }
    }
    if best.0 < 3 { Vec::new() } else { best.1 }
}

/// The way for a spot from those around it: they tell how far, and how much larger everything gets there.
fn between(good: &[(Point, Point)], p: Point) -> Point {
    // Close ones count most, but there is always one
    let counts = |q: Point| {
        let far = dot(minus(q, p), minus(q, p)) / (1.3 * GRID).powi(2);
        (-far).exp() + 1e-4 / (1.0 + far * far)
    };
    let all: f64 = good.iter().map(|(q, _)| counts(*q)).sum();
    if all <= 0.0 {
        return [0.0; 2];
    }
    let average = |of: &dyn Fn(&(Point, Point)) -> f64| good.iter().map(|g| of(g) * counts(g.0)).sum::<f64>() / all;
    let middle = [0, 1].map(|i| average(&|g| g.0[i]));
    let way = [0, 1].map(|i| average(&|g| g.1[i]));
    let along = average(&|g| dot(minus(g.0, middle), minus(g.1, way)));
    let wide = average(&|g| dot(minus(g.0, middle), minus(g.0, middle)));
    let grows = (along / (wide + 200.0)).clamp(-0.08, 0.08);
    [0, 1].map(|i| way[i] + (p[i] - middle[i]) * grows)
}

/// Where everything on a picture is on another one. An AI moves every part a little.
struct Field {
    way: Alignment,
    /// How much further it is at the points of a grid, `across` in a row.
    more: Vec<Point>,
    across: usize,
}

impl Field {
    fn new(picture: &RgbaImage, a: &Shades, b: &Shades, way: Alignment) -> Self {
        let [w, h] = [picture.width(), picture.height()].map(f64::from);
        let (nx, ny) = ((w / GRID).ceil() as usize + 1, (h / GRID).ceil() as usize + 1);
        let spots: Vec<Point> = (0..nx * ny).map(|i| [(i % nx) as f64 * GRID, (i / nx) as f64 * GRID]).collect();
        let reach = h * 0.03;
        let filled = |p: Point| {
            let inside = |d: Point| {
                let [x, y] = [p[0] + d[0], p[1] + d[1]];
                x >= 0.0 && y >= 0.0 && x < w && y < h && picture.get_pixel(x as u32, y as u32)[3] > 128
            };
            [[0.0, 0.0], [-60.0, 0.0], [60.0, 0.0], [0.0, -60.0], [0.0, 60.0]].into_iter().any(inside)
        };
        let found: Vec<Option<Point>> = spots
            .par_iter()
            .map(|p| {
                let there = align::find(a, b, way, *p, HALF, reach, 0.04).filter(|_| filled(*p))?;
                let (there, like) = align::refine(a, b, there, *p, HALF)?;
                let (to, from) = (there.apply(*p), way.apply(*p));
                (like > 0.8).then(|| [to[0] - from[0], to[1] - from[1]])
            })
            .collect();
        let good = agreeing(&spots.iter().zip(&found).filter_map(|(p, way)| Some((*p, (*way)?))).collect::<Vec<_>>());
        Self { way, more: spots.iter().map(|p| between(&good, *p)).collect(), across: nx }
    }
    /// Where a point of the picture is on the other one.
    fn apply(&self, p: Point) -> Point {
        let [gx, gy] = p.map(|n| n / GRID);
        let (ix, iy) = (gx as usize, gy as usize);
        let (fx, fy) = (gx - ix as f64, gy - iy as f64);
        let (nx, ny) = (self.across, self.more.len() / self.across);
        let at = |x: usize, y: usize| self.more[y.min(ny - 1) * nx + x.min(nx - 1)];
        let more = [0, 1].map(|i| {
            (at(ix, iy)[i] * (1.0 - fx) + at(ix + 1, iy)[i] * fx) * (1.0 - fy)
                + (at(ix, iy + 1)[i] * (1.0 - fx) + at(ix + 1, iy + 1)[i] * fx) * fy
        });
        let there = self.way.apply(p);
        [there[0] + more[0], there[1] + more[1]]
    }
    /// Redraws `other` so that everything is where it is on the picture.
    fn redraw(&self, (w, h): (u32, u32), other: &RgbaImage) -> RgbaImage {
        let mut out = RgbaImage::new(w, h);
        out.par_chunks_mut(w as usize * 4).enumerate().for_each(|(y, row)| {
            for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let there = self.apply([x as f64 + 0.5, y as f64 + 0.5]);
                *pixel = smooth(other, there.map(|n| n - 0.5));
            }
        });
        out
    }
}

/// A color between the pixels, from the 16 around it, which keeps lines sharp.
fn smooth(im: &RgbaImage, [x, y]: Point) -> [u8; 4] {
    let (left, top) = (x.floor(), y.floor());
    let weights = |t: f64| {
        let (t2, t3) = (t * t, t * t * t);
        [(-t3 + 2.0 * t2 - t) / 2.0, (3.0 * t3 - 5.0 * t2 + 2.0) / 2.0, (-3.0 * t3 + 4.0 * t2 + t) / 2.0, (t3 - t2) / 2.0]
    };
    let (wx, wy) = (weights(x - left), weights(y - top));
    let mut sum = [0.0; 4];
    for (j, wy) in wy.iter().enumerate() {
        for (i, wx) in wx.iter().enumerate() {
            let (px, py) = (left as i64 + i as i64 - 1, top as i64 + j as i64 - 1);
            if px < 0 || py < 0 || px >= i64::from(im.width()) || py >= i64::from(im.height()) {
                continue;
            }
            let c = im.get_pixel(px as u32, py as u32);
            let a = f64::from(c[3]) * wx * wy;
            for n in 0..3 {
                sum[n] += f64::from(c[n]) * a;
            }
            sum[3] += a;
        }
    }
    let a = sum[3];
    if a < 0.5 {
        return [0; 4];
    }
    [sum[0] / a, sum[1] / a, sum[2] / a, a].map(|n| n.round().clamp(0.0, 255.0) as u8)
}

/// Three colors per pixel.
struct Colors {
    w: usize,
    h: usize,
    all: Vec<[f32; 3]>,
}

impl Colors {
    /// On a background.
    fn of(picture: &RgbaImage, back: [u8; 3]) -> Self {
        let all = picture.par_chunks(4).map(|c| {
            let a = f32::from(c[3]) / 255.0;
            [0, 1, 2].map(|i| f32::from(c[i]) * a + f32::from(back[i]) * (1.0 - a))
        });
        Self { w: picture.width() as usize, h: picture.height() as usize, all: all.collect() }
    }
    /// Average of a square with `r` pixels on each side of the middle.
    fn averaged(&self, r: usize) -> Self {
        let line = |get: &dyn Fn(usize) -> [f32; 3], n: usize, out: &mut dyn FnMut(usize, [f32; 3])| {
            let mut sum = [0f64; 3];
            let mut count = 0.0;
            let mut change = |c: [f32; 3], by: f64| {
                for i in 0..3 {
                    sum[i] += f64::from(c[i]) * by;
                }
                count += by;
                (sum, count)
            };
            for i in 0..r.min(n) {
                change(get(i), 1.0);
            }
            for i in 0..n {
                let mut now = change([0.0; 3], 0.0);
                if i + r < n {
                    now = change(get(i + r), 1.0);
                }
                if i > r {
                    now = change(get(i - r - 1), -1.0);
                }
                out(i, now.0.map(|s| (s / now.1) as f32));
            }
        };
        let (w, h) = (self.w, self.h);
        let mut rows = vec![[0f32; 3]; w * h];
        rows.par_chunks_mut(w).zip(self.all.par_chunks(w)).for_each(|(o, row)| {
            line(&|i| row[i], w, &mut |i, c| o[i] = c);
        });
        let columns: Vec<Vec<[f32; 3]>> = (0..w)
            .into_par_iter()
            .map(|x| {
                let mut column = vec![[0f32; 3]; h];
                line(&|y| rows[y * w + x], h, &mut |y, c| column[y] = c);
                column
            })
            .collect();
        let mut all = rows;
        all.par_chunks_mut(w).enumerate().for_each(|(y, o)| {
            for (x, o) in o.iter_mut().enumerate() {
                *o = columns[x][y];
            }
        });
        Self { w, h, all }
    }
}

/// How much `other` has to change to have the shades of the picture, around each pixel. Only looks at
/// what is the same thing in both: `counts` is asked for every pixel.
fn shades(picture: &Colors, other: &Colors, reach: usize, counts: impl Fn(usize) -> bool + Sync) -> Colors {
    let (w, h) = (picture.w, picture.h);
    let same: Vec<([f32; 3], f32)> = (0..w * h)
        .into_par_iter()
        .map(|i| {
            let d = [0, 1, 2].map(|c| picture.all[i][c] - other.all[i][c]);
            if d.iter().all(|d| d.abs() < SHADE) && counts(i) { (d, 1.0) } else { ([0.0; 3], 0.0) }
        })
        .collect();
    let sum = Colors { w, h, all: same.par_iter().map(|s| s.0).collect() }.averaged(reach).averaged(reach);
    let count = Colors { w, h, all: same.par_iter().map(|s| [s.1; 3]).collect() }.averaged(reach).averaged(reach);
    let all = sum.all.par_iter().zip(&count.all).map(|(s, n)| if n[0] > 0.0005 { s.map(|s| s / n[0]) } else { [0.0; 3] });
    Colors { w, h, all: all.collect() }
}

/// Brightnesses that get a tone of their own, and how far apart they are.
const TONES: usize = 9;
const TONE_STEP: f32 = 32.0;
/// So little of the same thing around says nothing about its tone.
const FEW: f32 = 0.02;

/// Like `shades`, for what is cut out: what is as bright as a pixel decides about it. Skin next to black shorts may
/// be a little redder on one of the pictures, which says nothing about the shorts. Without anything alike around,
/// a color stays as it is.
fn tones(picture: &Colors, other: &Colors, reach: usize, counts: impl Fn(usize) -> bool + Sync) -> Colors {
    let (w, h) = (picture.w, picture.h);
    // Changes slowly, so squares of a few pixels are enough
    let cell = (reach / 8).max(1);
    let (cw, ch) = (w.div_ceil(cell), h.div_ceil(cell));
    let brightness = |c: [f32; 3]| {
        let level = (0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]).clamp(0.0, 255.0) / TONE_STEP;
        (level as usize, level.fract())
    };
    // The sum of the differences and their number
    let mut cells = vec![[[0f32; 4]; TONES]; cw * ch];
    cells.par_chunks_mut(cw).enumerate().for_each(|(cy, row)| {
        for y in cy * cell..((cy + 1) * cell).min(h) {
            for x in 0..w {
                let i = y * w + x;
                let d = [0, 1, 2].map(|c| picture.all[i][c] - other.all[i][c]);
                if d.iter().any(|d| d.abs() >= SHADE) || !counts(i) {
                    continue;
                }
                let (level, part) = brightness(other.all[i]);
                for (level, part) in [(level, 1.0 - part), (level + 1, part)] {
                    let sum = &mut row[x / cell][level];
                    for c in 0..3 {
                        sum[c] += d[c] * part;
                    }
                    sum[3] += part;
                }
            }
        }
    });
    let whole = (cell * cell) as f32;
    let near = reach / cell;
    let levels: Vec<[Colors; 2]> = (0..TONES)
        .into_par_iter()
        .map(|level| {
            let around = |get: &(dyn Fn([f32; 4]) -> [f32; 3] + Sync)| {
                let all = cells.iter().map(|c| get(c[level]).map(|n| n / whole)).collect();
                Colors { w: cw, h: ch, all }.averaged(near).averaged(near)
            };
            [around(&|c| [c[0], c[1], c[2]]), around(&|c| [c[3]; 3])]
        })
        .collect();
    let mut all = vec![[0f32; 3]; w * h];
    all.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let between = |n: usize, end: usize| {
            let at = ((n as f32 + 0.5) / cell as f32 - 0.5).clamp(0.0, (end - 1) as f32);
            [(at as usize, 1.0 - at.fract()), ((at as usize + 1).min(end - 1), at.fract())]
        };
        let rows = between(y, ch);
        for (x, out) in row.iter_mut().enumerate() {
            let (level, part) = brightness(other.all[y * w + x]);
            let mut sum = [0f32; 4];
            for (level, part) in [(level, 1.0 - part), (level + 1, part)] {
                for (cy, by) in rows {
                    for (cx, bx) in between(x, cw) {
                        let share = part * by * bx;
                        let [d, n] = &levels[level];
                        for c in 0..3 {
                            sum[c] += d.all[cy * cw + cx][c] * share;
                        }
                        sum[3] += n.all[cy * cw + cx][0] * share;
                    }
                }
            }
            *out = [0, 1, 2].map(|c| sum[c] / (sum[3] + FEW));
        }
    });
    Colors { w, h, all }
}

/// The parts, and without what is only between them.
fn differences(picture: &RgbaImage, other: &RgbaImage, back: [u8; 3]) -> (GrayImage, GrayImage) {
    let (w, h) = (picture.width() as usize, picture.height() as usize);
    let (a, b) = (Colors::of(picture, back), Colors::of(other, back));
    let solid = |i: usize| picture.as_raw()[i * 4 + 3] > 200 && other.as_raw()[i * 4 + 3] > 200;
    let mut shade = shades(&a, &b, 40, solid);
    // Where nothing is there is no shade
    shade.all.par_iter_mut().enumerate().for_each(|(i, shade)| {
        let there = f32::from(other.as_raw()[i * 4 + 3]) / 255.0;
        *shade = shade.map(|s| s * there);
    });
    let (a, b) = (a.averaged(1), b.averaged(1));
    // An outline that is a little off is still the same one: the closest color around counts
    let far: Vec<f32> = (0..w * h)
        .into_par_iter()
        .map(|i| {
            let (x, y) = ((i % w) as i64, (i / w) as i64);
            // In both directions: something small may be on either picture
            let mut least = [f32::MAX; 2];
            for dy in -1..=1 {
                for dx in -1..=1i64 {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        continue;
                    }
                    let n = ny as usize * w + nx as usize;
                    for (least, (own, other)) in least.iter_mut().zip([(i, n), (n, i)]) {
                        let d = [0, 1, 2].map(|c| (a.all[own][c] - b.all[other][c] - shade.all[i][c]).abs());
                        *least = least.min(d[0].max(d[1]).max(d[2]));
                    }
                }
            }
            least[0].max(least[1])
        })
        .collect();
    let over = |limit: f32| {
        let pixels = far.par_iter().map(|d| if *d > limit { 255 } else { 0 }).collect();
        GrayImage::from_raw(w as u32, h as u32, pixels).expect("size matches")
    };
    // Lines are not a thing
    let start = mask::shrink(&over(SURE), 3);
    let found = mask::spread(&start, &over(MAYBE));
    let closed = mask::shrink(&mask::grow(&found, 7), 7);
    let mut parts: Vec<_> = mask::parts(&closed).into_iter().filter(|p| p.len() >= 16).collect();
    parts.sort_by_key(|p| std::cmp::Reverse(p.len()));
    let mut out = GrayImage::new(w as u32, h as u32);
    for (n, part) in parts.iter().take(MOST_PARTS).enumerate() {
        for i in part {
            out.as_mut()[*i] = n as u8 + 1;
        }
    }
    (out, found)
}

/// Small holes in what was chosen: there both pictures only happen to have the same color.
fn without_holes(chosen: &GrayImage) -> GrayImage {
    let holes = mask::keep_parts(&mask::invert(chosen), |size, edge| !edge && size < 600);
    mask::either(chosen, &holes)
}

/// Around what was chosen as well, but without the edge of something else that was not chosen: what `larger`
/// has more stays where nothing differs, or where the same thing was chosen up to `reach` pixels away.
fn within(things: &[u16], chosen: &GrayImage, mut larger: GrayImage, reach: i64) -> GrayImage {
    let (w, h) = (i64::from(chosen.width()), i64::from(chosen.height()));
    larger.par_chunks_mut(w as usize).enumerate().for_each(|(y, row)| {
        for (x, v) in row.iter_mut().enumerate() {
            let i = y * w as usize + x;
            if *v == 0 || things[i] == 0 || chosen.as_raw()[i] > 0 {
                continue;
            }
            let (x, y) = (x as i64, y as i64);
            let same = |n: i64| chosen.as_raw()[n as usize] > 0 && things[n as usize] == things[i];
            let mut rows = (y - reach).max(0)..(y + reach + 1).min(h);
            if !rows.any(|ny| ((x - reach).max(0)..(x + reach + 1).min(w)).any(|nx| same(ny * w + nx))) {
                *v = 0;
            }
        }
    });
    larger
}

/// What has to be known around something to cut it out.
const ROOM: u32 = 120;

/// Its edge is where it was, only not jagged.
fn smoothed(m: &GrayImage) -> GrayImage {
    mask::soften(m, 0.8)
}

/// Left, top, width and height of what is not black.
fn area_of(m: &GrayImage) -> Option<[u32; 4]> {
    let [x0, y0, x1, y1] = mask::bounds(m)?;
    Some([x0, y0, x1 - x0, y1 - y0].map(|n| n as u32))
}

impl Compared {
    /// Cuts one out. `chosen` is where it is, and exactly that is taken. `drawn`: the first picture shows it, not
    /// the other one. `None` if nothing was chosen. This is made again and again while something is painted, so it
    /// only looks at what is around.
    pub fn cut(&self, chosen: &GrayImage, drawn: bool) -> Option<Cut> {
        let chosen = &mask::above(chosen, 127);
        let [left, top, w, h] = area_of(chosen)?;
        let [right, bottom] = [(left + w + ROOM).min(chosen.width()), (top + h + ROOM).min(chosen.height())];
        let [left, top] = [left, top].map(|n| n.saturating_sub(ROOM));
        let around = [left, top, right - left, bottom - top];
        let near = imageops::crop_imm(chosen, left, top, around[2], around[3]).to_image();
        let mut cut = self.part(around).cut_here(&near, drawn)?;
        cut.area[0] += left;
        cut.area[1] += top;
        Some(cut)
    }
    /// What was chosen as well as what is around it and between its parts, but nothing of another thing. For what
    /// was chosen without its edges: by the numbers of `parts`, or with an older version of this program, which
    /// cut out more than was painted.
    pub fn widened(&self, chosen: &GrayImage, drawn: bool) -> GrayImage {
        let chosen = &mask::above(chosen, 127);
        let closed = without_holes(&mask::shrink(&mask::grow(chosen, 13), 13));
        within(&self.things[usize::from(!drawn)], chosen, mask::grow(&closed, 7), 9)
    }
    fn cut_here(&self, chosen: &GrayImage, drawn: bool) -> Option<Cut> {
        let part = smoothed(chosen);
        // Where it is put on again it covers the soft edge as well: then the picture is exactly as it was
        let wide = smoothed(&mask::grow(chosen, 13));
        let area = area_of(if drawn { &wide } else { &part })?;
        let [x0, y0, x1, y1] = [area[0], area[1], area[0] + area[2], area[1] + area[3]].map(i64::from);

        // The other picture may be a little lighter or have another tone. Around the part both show the same
        let room = 60;
        let [left, top] = [x0, y0].map(|n| (n - room).max(0) as u32);
        let [right, bottom] = [(x1, picture_end(self, 0)), (y1, picture_end(self, 1))].map(|(n, end)| (n + room).min(end) as u32);
        let near = |im: &RgbaImage| imageops::crop_imm(im, left, top, right - left, bottom - top).to_image();
        let (picture, mut other) = (near(&self.picture), near(&self.other));
        let outside = imageops::crop_imm(chosen, left, top, right - left, bottom - top).to_image();
        let solid = |i: usize| {
            outside.as_raw()[i] == 0 && picture.as_raw()[i * 4 + 3] > 250 && other.as_raw()[i * 4 + 3] > 250
        };
        let reach = (area[2].max(area[3]) / 5).clamp(8, 60) as usize;
        let shade = tones(&Colors::of(&picture, [110; 3]), &Colors::of(&other, [110; 3]), reach, solid);
        for (pixel, shade) in other.pixels_mut().zip(&shade.all) {
            for c in 0..3 {
                pixel[c] = (f32::from(pixel[c]) + shade[c]).round().clamp(0.0, 255.0) as u8;
            }
        }
        let mut matched = self.other.clone();
        imageops::replace(&mut matched, &other, left.into(), top.into());

        let (with, without) = if drawn {
            (Patch::new(&self.picture, &wide, area), Some(Patch::new(&matched, &part, area)))
        } else {
            (Patch::new(&matched, &part, area), None)
        };
        Some(Cut { area, with, without })
    }
}

fn picture_end(c: &Compared, axis: usize) -> i64 {
    i64::from([c.picture.width(), c.picture.height()][axis])
}

impl Cut {
    /// The part of the first picture where it is, with it and without it, to look at before it is saved.
    pub fn shown(&self, picture: &RgbaImage) -> [RgbaImage; 2] {
        let [left, top, w, h] = self.area;
        let area = [0.0, 0.0, f64::from(w), f64::from(h)];
        let mut without = imageops::crop_imm(picture, left, top, w, h).to_image();
        if let Some(patch) = &self.without {
            patch.put(&mut without, area, None);
        }
        let mut with = without.clone();
        self.with.put(&mut with, area, None);
        [with, without]
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use image::{Rgb, RgbImage};

    use super::*;
    use crate::copying::What;
    use crate::project::{NewVersion, Place, Project};
    use crate::templates::Start;

    impl Cut {
        fn whole(&self, picture: &RgbaImage) -> [RgbaImage; 2] {
            self.shown(picture).map(|part| {
                let mut all = picture.clone();
                imageops::replace(&mut all, &part, self.area[0].into(), self.area[1].into());
                all
            })
        }
    }

    const SIZE: [u32; 2] = [200, 400];
    const BAND: [u32; 4] = [60, 30, 80, 20];

    /// A figure with enough lines to be compared, with or without a band.
    fn figure(band: bool) -> RgbaImage {
        RgbaImage::from_fn(SIZE[0], SIZE[1], |x, y| {
            let line = (x * 7 + y * 3) % 41 < 3 || (x + 2 * y) % 57 < 3;
            let on = band && (BAND[0]..BAND[0] + BAND[2]).contains(&x) && (BAND[1]..BAND[1] + BAND[3]).contains(&y);
            image::Rgba(if on { [10, 10, 20, 255] } else if line { [120, 90, 80, 255] } else { [230, 200, 190, 255] })
        })
    }

    fn inside(x: u32, y: u32, grown: u32) -> bool {
        let [left, top, w, h] = BAND;
        (left - grown..left + w + grown).contains(&x) && (top - grown..top + h + grown).contains(&y)
    }

    fn far(a: &RgbaImage, b: &RgbaImage) -> u8 {
        a.as_raw().iter().zip(b.as_raw()).map(|(a, b)| a.abs_diff(*b)).max().unwrap()
    }

    /// Everything that differs.
    fn chosen(compared: &Compared) -> GrayImage {
        let all = compared.things[0].iter().map(|n| if *n > 0 { 255 } else { 0 }).collect();
        GrayImage::from_raw(compared.parts.width(), compared.parts.height(), all).unwrap()
    }

    fn cut() -> Cut {
        let compared = compare(figure(true), &figure(false), &[Alignment { scale: 1.0, offset: [0.0; 2] }], None);
        compared.cut(&chosen(&compared), true).unwrap()
    }

    #[test]
    fn the_difference_can_be_put_on_and_taken_off() {
        for (picture, other, drawn) in [(true, false, true), (false, true, false)] {
            let compared = compare(figure(picture), &figure(other), &[Alignment { scale: 1.0, offset: [0.0; 2] }], None);
            assert!(compared.parts.pixels().any(|p| p[0] > 0));
            for (x, y, part) in compared.parts.enumerate_pixels() {
                assert!(part[0] == 0 || inside(x, y, 8), "{x} {y}");
            }
            let cut = compared.cut(&chosen(&compared), drawn).unwrap();
            let [with, without] = cut.whole(&compared.picture);
            assert!(far(&with, &figure(true)) < 40 && far(&without, &figure(false)) < 40, "{drawn}");
            assert!(compared.cut(&GrayImage::new(SIZE[0], SIZE[1]), drawn).is_none());
        }
    }

    /// A string with a pendant next to a belt, like a necklace. They touch each other.
    #[test]
    fn things_that_touch_are_chosen_one_by_one() {
        let (skin, brown, green, blue) = ([230, 200, 190], [90, 60, 45], [40, 150, 100], [60, 90, 200]);
        let picture = |worn: bool| {
            RgbaImage::from_fn(300, 300, |x, y| {
                let [r, g, b] = match (x, y) {
                    (_, 160..200) if worn => blue,
                    (130..170, 120..160) if worn => green,
                    (147..153, 20..120) if worn => brown,
                    _ if (x * 7 + y * 3) % 41 < 3 => [120, 90, 80],
                    _ => skin,
                };
                Rgba([r, g, b, 255])
            })
        };
        let compared = compare(picture(false), &picture(true), &[Alignment { scale: 1.0, offset: [0.0; 2] }], None);
        let thing = |x: u32, y: u32| compared.things[1][(y * 300 + x) as usize];
        let all = [thing(150, 60), thing(150, 140), thing(20, 180)];
        assert!(all.iter().all(|n| *n > 0) && all[0] != all[1] && all[1] != all[2] && all[0] != all[2], "{all:?}");
        assert_eq!(thing(20, 180), thing(280, 180));
        // Only the pendant: nothing of the belt under it
        let pendant = GrayImage::from_fn(300, 300, |x, y| Luma([if thing(x, y) == all[1] { 255 } else { 0 }]));
        let [with, _] = compared.cut(&pendant, false).unwrap().whole(&compared.picture);
        assert!(with.get_pixel(150, 140)[1] > 130 && with.get_pixel(150, 140)[0] < 60);
        let belt = (100..200).flat_map(|x| (165..200).map(move |y| (x, y)));
        assert!(belt.into_iter().all(|(x, y)| with.get_pixel(x, y)[2] < 195), "a trace of the belt");
    }

    /// Something small painted on a pendant brings nothing of what is around it.
    #[test]
    fn only_what_was_painted_is_taken() {
        let picture = |worn: bool| {
            RgbaImage::from_fn(300, 300, |x, y| {
                let line = (x * 7 + y * 3) % 41 < 3;
                Rgba(if worn && (130..170).contains(&x) && (120..160).contains(&y) { [40, 150, 100, 255] }
                    else if line { [120, 90, 80, 255] } else { [230, 200, 190, 255] })
            })
        };
        let compared = compare(picture(false), &picture(true), &[Alignment { scale: 1.0, offset: [0.0; 2] }], None);
        let dot = |x: u32, y: u32| (145..151).contains(&x) && (140..146).contains(&y);
        let painted = GrayImage::from_fn(300, 300, |x, y| Luma([if dot(x, y) { 255 } else { 0 }]));
        let [with, _] = compared.cut(&painted, false).unwrap().whole(&compared.picture);
        for (x, y, now) in with.enumerate_pixels() {
            let near = (143..153).contains(&x) && (138..148).contains(&y);
            assert!(near || now == compared.picture.get_pixel(x, y), "{x} {y}");
        }
        assert!(with.get_pixel(148, 143)[0] < 60);
        // One that is taken as a whole has its edges
        let whole = compared.cut(&chosen(&compared), false).unwrap().whole(&compared.picture);
        assert!(far(&whole[0], &picture(true)) < 40);
        // Also what was painted with an older version, which cut out more
        assert!(compared.widened(&painted, false).pixels().filter(|p| p[0] > 0).count() > 100);
    }

    /// Skin that is a little redder on the first picture: skin under a thing gets that tone, black shorts between it
    /// stay black.
    #[test]
    fn each_thing_keeps_its_own_tone() {
        let shorts = |x: u32, y: u32| (40..260).contains(&x) && (100..400).contains(&y);
        let bare = |x: u32, y: u32| (120..180).contains(&x) && (230..290).contains(&y);
        let picture = |worn: bool| {
            RgbaImage::from_fn(300, 500, |x, y| {
                let line = (x * 7 + y * 3) % 41 < 3;
                let [r, g, b] = if worn && shorts(x, y) && !bare(x, y) { [45, 43, 48] }
                    else if !worn && shorts(x, y) { [70, 120, 200] }
                    else if line { [120, 90, 80] } else { [220, 190, 180] };
                Rgba(if worn || shorts(x, y) { [r, g, b, 255] } else { [r + 20, g - 10, b - 14, 255] })
            })
        };
        let compared = Compared::aligned(picture(false), picture(true));
        let painted = GrayImage::from_fn(300, 500, |x, y| Luma([if shorts(x, y) { 255 } else { 0 }]));
        let [with, _] = compared.cut(&painted, false).unwrap().whole(&compared.picture);
        for (x, y, now) in with.enumerate_pixels() {
            let [r, g, b, _] = now.0;
            let inside = (44..256).contains(&x) && (104..396).contains(&y);
            if inside && !((116..184).contains(&x) && (226..294).contains(&y)) {
                assert!(r.abs_diff(45) < 4 && g.abs_diff(43) < 4 && b.abs_diff(48) < 4, "{x} {y} {now:?}");
            }
        }
    }

    /// The window takes out `instead` and adds `alone`. That has to look like `put`, also where the thing is
    /// smaller than what was there before, such as a string next to shorts.
    #[test]
    fn the_window_shows_what_put_does() {
        let look = |worn: bool| {
            RgbaImage::from_fn(120, 120, |x, y| {
                let string = !worn && (80..110).contains(&x) && (50..56).contains(&y);
                if (30..80).contains(&x) { if worn { Rgba([60, 50, 40, 255]) } else { Rgba([230, 200, 190, 255]) } }
                    else if string { Rgba([250, 250, 250, 255]) } else { Rgba([0; 4]) }
            })
        };
        let part = smoothed(&GrayImage::from_fn(120, 120, |x, y| {
            Luma([if (20..115).contains(&x) && (30..90).contains(&y) { 255 } else { 0 }])
        }));
        let patch = Patch::new(&look(true), &part, [0, 0, 120, 120]);
        let mut put = look(false);
        patch.put(&mut put, [0.0, 0.0, 120.0, 120.0], None);
        assert_eq!(put.get_pixel(95, 52)[3], 0, "the string is still there");
        let (bare, instead, alone) = (look(false), patch.instead(), patch.alone());
        for (x, y, put) in put.enumerate_pixels() {
            let strong = |p: &Rgba<u8>, c: usize| f64::from(p[c]) * f64::from(p[3]) / 255.0;
            let rest = 1.0 - f64::from(instead.get_pixel(x, y)[3]) / 255.0;
            for c in 0..3 {
                let window = strong(bare.get_pixel(x, y), c) * rest + strong(alone.get_pixel(x, y), c);
                assert!((window - strong(put, c)).abs() < 3.0, "{x} {y}: {window} {put:?}");
            }
        }
    }

    #[test]
    fn a_color_keeps_its_shades() {
        let paint = Paint { own: [200, 150, 50], color: [40, 90, 200] };
        let gray = |c: [f64; 3]| light(paint.over(c));
        assert!(gray([20.0, 15.0, 5.0]) < 20.0 && gray([250.0, 240.0, 220.0]) > 200.0);
        assert!(gray([100.0, 75.0, 25.0]) < gray([200.0, 150.0, 50.0]));
        assert_eq!(Paint { own: [200, 150, 50], color: [200, 150, 50] }.over([12.0, 100.0, 7.0]), [12.0, 100.0, 7.0]);
    }

    #[test]
    fn colors_are_settings_of_the_wallpaper() {
        let top = tempfile::tempdir().unwrap();
        let (p, key) = project(top.path());
        for name in ["Bracelets", "Glasses", "Headband"] {
            p.add_accessory(&key, name, true, &cut()).unwrap();
        }
        // Older versions of this program could add those
        let mut list = p.version(&key).unwrap().info.accessories;
        for a in &mut list[..2] {
            a.paint = Some(Paint { own: [255, 153, 51], color: [255, 153, 51] });
        }
        (list[1].fixed, list[1].drawn) = (true, false);
        p.set_accessories(&key, list).unwrap();
        let v = p.version(&key).unwrap();
        let n = v.info.id;
        let settings = || file(&p, "project.json")["general"]["properties"].clone();
        let all = settings();
        let mut found: Vec<_> = all.as_object().unwrap().iter().filter(|(name, _)| name.starts_with("accessory")).collect();
        found.sort_by_key(|(_, s)| s["order"].as_i64());
        let short: Vec<_> = found.iter().map(|(name, s)| (name.as_str(), s["text"].as_str().unwrap(), s["condition"].as_str().unwrap())).collect();
        let (here, one) = ("!removecharacter.value && charactername.value == 'alice' && version_alice.value == 'original'".to_owned(), format!("accessory{n}_1"));
        assert_eq!(short, [
            (one.as_str(), "Bracelets", here.as_str()),
            (&format!("{one}color"), "Bracelets color", &format!("{here} && {one}.value")),
            (&format!("accessory{n}_2color"), "Glasses color", &here),
            (&format!("accessory{n}_3"), "Headband", &here),
        ]);
        assert_eq!(found[1].1["value"], "1.00000 0.60000 0.20000");
        // What only gets another color is always there, and comes last
        let last = effects(&p).pop().unwrap();
        assert_eq!((last["name"].as_str(), last["visible"].as_bool()), (Some("Glasses"), Some(true)));
        assert_eq!(last["passes"][0]["constantshadervalues"]["color"]["user"], format!("accessory{n}_2color"));

        // A color of the program is the default; one from Wallpaper Engine stays if only something else changes
        let mut list = v.info.accessories;
        assert!(list[1].on && list[1].fixed);
        list[1].paint.as_mut().unwrap().color = [0, 0, 255];
        (list[1].on, list[1].moved) = (false, [9.0, 9.0]);
        let mut changed = file(&p, "project.json");
        changed["general"]["properties"][&format!("{one}color")]["value"] = "0 1 0".into();
        fs::write(p.wallpaper().join("project.json"), changed.to_string()).unwrap();
        p.set_accessories(&key, list).unwrap();
        assert_eq!(settings()[&format!("accessory{n}_2color")]["value"], "0.00000 0.00000 1.00000");
        assert_eq!(settings()[&format!("{one}color")]["value"], "0 1 0");
        let v = p.version(&key).unwrap();
        assert!(v.info.accessories[1].on && v.info.accessories[1].moved == [0.0; 2]);
        p.set_accessories(&key, Vec::new()).unwrap();
        assert!(!settings().as_object().unwrap().keys().any(|name| name.starts_with("accessory")));
    }

    fn project(top: &std::path::Path) -> (Project, String) {
        let root = top.join("one");
        Project::create(&root, "One", Start::CharacterStage, None).unwrap();
        let p = Project::open(&root).unwrap();
        let source = top.join("picture.png");
        let picture = figure(true);
        let plain = RgbImage::from_fn(SIZE[0], SIZE[1], |x, y| { let c = picture[(x, y)]; Rgb([c[0], c[1], c[2]]) });
        plain.save(&source).unwrap();
        let add = |version: &str| p.add(&NewVersion {
            character: "Alice", pose: "Standing", version, label: version, source: &source,
            source_size: SIZE, enlarged: None, plain: &plain, alpha: &GrayImage::from_pixel(SIZE[0], SIZE[1], Luma([255])),
            crop: [0, 0, 200, 400], tip: None, items: Vec::new(), limit: None,
            place: Place { x: 900.0, y: 500.0, scale: 1.0 },
        }).unwrap();
        let key = add("Original").key;
        add("Other");
        (p, key)
    }

    fn file(p: &Project, name: &str) -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(p.wallpaper().join(name)).unwrap()).unwrap()
    }
    fn effects(p: &Project) -> Vec<serde_json::Value> {
        p.load().unwrap().objects().iter()
            .flat_map(|o| o["effects"].as_array().cloned().unwrap_or_default())
            .filter(|e| e["file"] == EFFECT).collect()
    }
    fn switches(p: &Project) -> Vec<(String, String, bool)> {
        file(p, "project.json")["general"]["properties"].as_object().unwrap().iter()
            .filter(|(name, _)| name.starts_with("accessory"))
            .map(|(name, v)| (name.clone(), v["text"].as_str().unwrap().into(), v["value"].as_bool().unwrap())).collect()
    }

    /// How many settings have the same place in the list as another one. The template has one such pair.
    fn double(p: &Project) -> usize {
        let settings = file(p, "project.json");
        let orders: Vec<_> = settings["general"]["properties"].as_object().unwrap().values().map(|v| v["order"].as_i64()).collect();
        orders.iter().enumerate().filter(|(i, o)| orders[..*i].contains(o)).count()
    }

    #[test]
    fn an_accessory_has_a_switch_of_its_own() {
        let top = tempfile::tempdir().unwrap();
        let (p, key) = project(top.path());
        assert!(switches(&p).is_empty() && effects(&p).is_empty());
        let before = double(&p);
        let id = p.add_accessory(&key, "Headband", true, &cut()).unwrap();
        assert_eq!((id, p.add_accessory(&key, "Mole", false, &cut()).unwrap()), (1, 2));
        let number = p.version(&key).unwrap().info.id;
        let names = [format!("accessory{number}_1"), format!("accessory{number}_2")];
        assert_eq!(switches(&p), [(names[0].clone(), "Headband".into(), true), (names[1].clone(), "Mole".into(), false)]);
        let all = effects(&p);
        assert_eq!(all.len(), 2);
        assert_eq!(all[1]["visible"], serde_json::json!({ "user": names[1], "value": false }));
        let properties = file(&p, "project.json")["general"]["properties"].clone();
        assert_eq!(properties[&names[0]]["condition"], "!removecharacter.value && charactername.value == 'alice' && version_alice.value == 'original'");
        assert_eq!(double(&p), before);

        // What was set in Wallpaper Engine stays, unless the program changes just that
        let path = p.wallpaper().join("project.json");
        let mut settings = file(&p, "project.json");
        settings["general"]["properties"][&names[1]]["value"] = true.into();
        fs::write(&path, settings.to_string()).unwrap();
        let mut list = p.version(&key).unwrap().info.accessories;
        (list[0].moved, list[0].scale, list[0].on) = ([10.0, -5.0], 1.5, false);
        list[0].name = "Bandana".into();
        p.set_accessories(&key, list.clone()).unwrap();
        assert_eq!(switches(&p), [(names[0].clone(), "Bandana".into(), false), (names[1].clone(), "Mole".into(), true)]);
        assert_ne!(effects(&p)[0]["passes"][0]["constantshadervalues"]["place"], all[0]["passes"][0]["constantshadervalues"]["place"]);
        assert_eq!(effects(&p)[0]["id"], all[0]["id"]);
        list[1].name = " ".into();
        assert_eq!(p.set_accessories(&key, list.clone()).unwrap_err().code, "namesMissing");

        // Another name of the version, and away and back again
        let key = p.rename(&key, "White", None).unwrap();
        assert_eq!((switches(&p).len(), effects(&p).len()), (2, 2));
        for effect in effects(&p) {
            assert!(p.has_asset(effect["passes"][0]["textures"][1].as_str().unwrap()));
        }
        p.remove(&key).unwrap();
        assert!(switches(&p).is_empty() && effects(&p).is_empty());
        let removed = p.removed().unwrap();
        assert_eq!(p.restore(&removed[0].name).unwrap(), key);
        assert_eq!((switches(&p).len(), effects(&p).len()), (2, 2));

        // Without any the picture is the one from before
        p.set_accessories(&key, Vec::new()).unwrap();
        assert!(switches(&p).is_empty() && effects(&p).is_empty());
        // Its number is not used again while its pictures are there
        assert_eq!(p.add_accessory(&key, "New", true, &cut()).unwrap(), 3);
    }

    #[test]
    fn nothing_changes_if_it_cannot_be_saved() {
        use std::os::windows::fs::OpenOptionsExt;
        let top = tempfile::tempdir().unwrap();
        let (p, key) = project(top.path());
        p.add_accessory(&key, "Headband", true, &cut()).unwrap();
        let before = [fs::read(p.wallpaper().join("scene.json")).unwrap(), fs::read(p.wallpaper().join("project.json")).unwrap()];
        {
            let _open = fs::OpenOptions::new().read(true).share_mode(1).open(p.wallpaper().join("project.json")).unwrap();
            assert_eq!(p.add_accessory(&key, "Mole", true, &cut()).unwrap_err().code, "file");
            assert_eq!(p.set_accessories(&key, Vec::new()).unwrap_err().code, "file");
        }
        assert!(before == [fs::read(p.wallpaper().join("scene.json")).unwrap(), fs::read(p.wallpaper().join("project.json")).unwrap()]);
        let v = p.version(&key).unwrap();
        assert_eq!(v.info.accessories.len(), 1);
        assert!(!v.accessory_file(2, false).exists() && p.has_asset(&format!("{}_accessory-1", v.asset())));
    }

    #[test]
    fn a_picture_shows_what_is_worn() {
        let top = tempfile::tempdir().unwrap();
        let (p, key) = project(top.path());
        p.add_accessory(&key, "Headband", true, &cut()).unwrap();
        let v = p.version(&key).unwrap();
        assert!(far(&v.worn().unwrap(), &figure(true)) < 40);
        let mut list = v.info.accessories;
        list[0].on = false;
        p.set_accessories(&key, list).unwrap();
        assert!(far(&p.version(&key).unwrap().worn().unwrap(), &figure(false)) < 40);
    }

    #[test]
    fn any_accessory_can_lie_over_the_others() {
        let top = tempfile::tempdir().unwrap();
        let (p, key) = project(top.path());
        let colored = |color: [u8; 4]| {
            let mut cut = cut();
            let half = cut.with.0.width() / 2;
            cut.with.0.enumerate_pixels_mut().filter(|(x, _, _)| *x < half).for_each(|(_, _, c)| *c = Rgba(color));
            cut
        };
        for (name, color) in [("Skirt", [250, 0, 0, 255]), ("Mole", [0, 250, 0, 255])] {
            p.add_accessory(&key, name, true, &colored(color)).unwrap();
        }
        let names = || effects(&p).iter().map(|e| e["name"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        let seen = || {
            let v = p.version(&key).unwrap();
            let [left, top, w, h] = v.info.accessories[0].area;
            let c = v.worn().unwrap()[(left + w / 2, top + h / 2)];
            if c[0] > c[1] { "Skirt" } else { "Mole" }
        };
        assert_eq!((names(), seen()), (vec!["Skirt".into(), "Mole".into()], "Mole"));

        let (before, ids) = (switches(&p), effects(&p));
        let mut list = p.version(&key).unwrap().info.accessories;
        list[0].layer = 1;
        p.set_accessories(&key, list).unwrap();
        assert_eq!((names(), seen()), (vec!["Mole".into(), "Skirt".into()], "Skirt"));
        // Only that: the settings stay where they are, and the effects keep their numbers
        assert_eq!(switches(&p), before);
        assert_eq!([effects(&p)[1]["id"].clone(), effects(&p)[0]["id"].clone()], [ids[0]["id"].clone(), ids[1]["id"].clone()]);

        // A new one lies over all of them
        p.add_accessory(&key, "Belt", true, &cut()).unwrap();
        assert_eq!(names(), ["Mole", "Skirt", "Belt"]);
    }

    /// Whatever is painted later: the number, the place and the switch stay.
    #[test]
    fn an_accessory_can_be_painted_again() {
        let folder = tempfile::tempdir().unwrap();
        let (p, key) = project(folder.path());
        let compared = compare(figure(true), &figure(false), &[Alignment { scale: 1.0, offset: [0.0; 2] }], None);
        let whole = chosen(&compared);
        let half = GrayImage::from_fn(SIZE[0], SIZE[1], |x, y| Luma([if x < 100 { whole.get_pixel(x, y)[0] } else { 0 }]));
        let cuts = [&whole, &half].map(|c| compared.cut(c, true).unwrap());
        let made = Made { second: Source::File, exact: true };
        let painted = |n: usize| Painted { cut: &cuts[n], compared: &compared, chosen: [&whole, &half][n], made: made.clone() };
        assert_eq!(p.add_painted(&key, "Band", true, &painted(0)).unwrap(), 1);
        let mut all = p.version(&key).unwrap().info.accessories;
        (all[0].moved, all[0].scale) = ([4.0, 6.0], 1.5);
        p.set_accessories(&key, all.clone()).unwrap();

        let again = p.reopen_accessory(&key, 1).unwrap();
        assert!(again.chosen == whole && again.drawn && !again.missing && again.second == Source::File);
        p.change_accessory(&key, 1, "Half", false, &painted(1)).unwrap();
        let new = p.version(&key).unwrap().info.accessories;
        assert_eq!((new.len(), new[0].id, new[0].name.as_str(), new[0].on, new[0].scale), (1, 1, "Half", false, 1.5));
        assert!(new[0].area[2] < all[0].area[2] && p.reopen_accessory(&key, 1).unwrap().chosen == half);
        // The left edge is where it was
        assert!((new[0].place()[0] - all[0].place()[0]).abs() < 0.01, "{:?} {:?}", new[0], all[0]);

        // One of an older version of this program: about the same is painted
        let mut old = new.clone();
        old[0].made = None;
        p.set_accessories(&key, old).unwrap();
        let again = p.reopen_accessory(&key, 1).unwrap();
        let off = again.chosen.iter().zip(half.iter()).filter(|(a, b)| a != b).count();
        assert!(off < 150, "{off}");
    }

    /// Its second picture is gone, or there never was one: what was cut out is enough to go on.
    #[test]
    fn a_missing_second_picture_is_made_again() {
        let folder = tempfile::tempdir().unwrap();
        let (p, key) = project(folder.path());
        for (id, drawn) in [(1, true), (2, false)] {
            let compared = compare(figure(true), &figure(!drawn), &[Alignment { scale: 1.0, offset: [0.0; 2] }], None);
            let other = compare(figure(true), &figure(false), &[Alignment { scale: 1.0, offset: [0.0; 2] }], None);
            let compared = if drawn { compared } else { Compared::aligned(figure(true), other.other) };
            let whole = chosen(&compared);
            let cut = compared.cut(&whole, drawn).unwrap();
            let painted = Painted { cut: &cut, compared: &compared, chosen: &whole, made: Made { second: Source::Version(99), exact: true } };
            assert_eq!(p.add_painted(&key, "Band", drawn, &painted).unwrap(), id);
            let again = p.reopen_accessory(&key, id).unwrap();
            assert!(again.missing && again.chosen == whole && again.drawn == drawn && again.second == Source::File);
            let new = again.compared.cut(&again.chosen, drawn).unwrap();
            let (old, new) = (cut.whole(&compared.picture), new.whole(&again.compared.picture));
            for n in 0..2 {
                assert!(far(&old[n], &new[n]) < 40, "{id} {n} {}", far(&old[n], &new[n]));
            }
        }
        // What older versions wrote
        let old = r#"{ "how": { "drawn": true, "removable": true, "colored": false, "gold": true }, "second": "nothing" }"#;
        assert_eq!(serde_json::from_str::<Made>(old).unwrap().second, Source::Nothing);
    }

    /// Nobody has to paint it again on the other versions, whether they were drawn with it or not.
    #[test]
    fn an_accessory_is_copied_to_other_versions() {
        let folder = tempfile::tempdir().unwrap();
        let (p, key) = project(folder.path());
        let add = |version: &str, band: bool| {
            let picture = figure(band);
            let plain = RgbImage::from_fn(SIZE[0], SIZE[1], |x, y| { let c = picture[(x, y)]; Rgb([c[0], c[1], c[2]]) });
            p.add(&NewVersion {
                character: "Alice", pose: "Standing", version, label: version, source: &folder.path().join("picture.png"),
                source_size: SIZE, enlarged: None, plain: &plain, alpha: &GrayImage::from_pixel(SIZE[0], SIZE[1], Luma([255])),
                crop: [0, 0, 200, 400], tip: None, items: Vec::new(), limit: None,
                place: Place { x: 900.0, y: 500.0, scale: 1.0 },
            }).unwrap().key
        };
        let to = [add("Bare", false), "alice/standing/other".to_owned()];
        let compared = compare(figure(true), &figure(false), &[Alignment { scale: 1.0, offset: [0.0; 2] }], None);
        let whole = chosen(&compared);
        let cut = compared.cut(&whole, true).unwrap();
        let painted = Painted { cut: &cut, compared: &compared, chosen: &whole, made: Made { second: Source::File, exact: true } };
        let id = p.add_painted(&key, "Band", true, &painted).unwrap();
        let before = [&to[0], &to[1]].map(|k| (file(&p, "project.json"), fs::read(p.version(k).unwrap().folder.join("info.json")).unwrap()));

        let (kept, missing) = p.copy(&key, What::Accessory(id), &to, |_| ()).unwrap();
        assert!(kept.len() == 2 && missing.is_empty(), "{missing:?}");
        for (key, drawn) in to.iter().zip([false, true]) {
            let v = p.version(key).unwrap();
            let [a] = v.info.accessories.as_slice() else { panic!("{:?}", v.info.accessories) };
            assert_eq!((a.name.as_str(), a.on, a.drawn), ("Band", true, drawn));
            let bare = v.uncovered().unwrap();
            assert!(far(&v.worn().unwrap(), &figure(true)) < 40 && far(&bare, &figure(false)) < 40, "{key}");
            // It can be painted again there
            assert!(!p.reopen_accessory(key, a.id).unwrap().missing);
        }
        // Once more: the same one is replaced
        let mut off = p.version(&to[0]).unwrap().info.accessories;
        off[0].on = false;
        p.set_accessories(&to[0], off).unwrap();
        p.copy(&key, What::Accessory(id), &to, |_| ()).unwrap();
        assert!(to.iter().all(|k| p.version(k).unwrap().info.accessories.len() == 1));
        assert_eq!([0, 1].map(|n| p.version(&to[n]).unwrap().info.accessories[0].on), [false, true]);

        p.take_back(&p.copy(&key, What::Accessory(id), &to, |_| ()).unwrap().0).unwrap();
        assert!(to.iter().all(|k| p.version(k).unwrap().info.accessories.len() == 1));
        p.set_accessories(&to[1], Vec::new()).unwrap();
        assert_eq!(p.take_back(&kept).unwrap_err().code, "changedSince");
        p.set_accessories(&to[0], Vec::new()).unwrap();
        let (kept, _) = p.copy(&key, What::Accessory(id), &to, |_| ()).unwrap();
        p.take_back(&kept).unwrap();
        for (key, (settings, info)) in to.iter().zip(before) {
            assert_eq!(fs::read(p.version(key).unwrap().folder.join("info.json")).unwrap(), info);
            // Only the numbers of the order may be others
            let now = file(&p, "project.json");
            let all = |of: &serde_json::Value| -> Vec<(String, [String; 3])> {
                let all = of["general"]["properties"].as_object().unwrap().clone();
                let mut all: Vec<_> = all.into_iter()
                    .map(|(name, s)| (name, ["text", "value", "condition"].map(|k| s[k].to_string()))).collect();
                all.sort();
                all
            };
            assert_eq!(all(&now), all(&settings));
        }
    }

    /// They are in the category "Character", and the ones of older versions of this program get there.
    #[test]
    fn accessories_and_the_cigarette_belong_to_the_character() {
        let top = tempfile::tempdir().unwrap();
        let (p, key) = project(top.path());
        for name in ["Headband", "Mole"] {
            p.add_accessory(&key, name, true, &cut()).unwrap();
        }
        let sorted = || {
            let all = file(&p, "project.json")["general"]["properties"].as_object().unwrap().clone();
            let mut all: Vec<_> = all.into_iter().map(|(name, s)| (crate::project::order(&s), name, s["type"] == "group")).collect();
            all.sort();
            all
        };
        let names = |all: &[(i64, String, bool)]| all.iter().map(|(_, name, _)| name.clone()).collect::<Vec<_>>();
        let own = ["headingaccessories", "accessory1_1", "accessory1_2", "cigarette"];
        let new = sorted();
        let at = new.iter().position(|s| s.1 == HEADING).unwrap();
        assert_eq!(names(&new)[at..at + 4], own, "{new:?}");
        assert!(new[at - 1].1.starts_with("charactersize"));
        assert_eq!(new.iter().filter(|s| s.2 && s.0 < new[at].0).count(), 2);
        p.set_accessories(&key, p.version(&key).unwrap().info.accessories).unwrap();
        assert_eq!(sorted(), new);

        // Two categories of their own, below everything else
        let mut settings = file(&p, "project.json");
        let properties = settings["general"]["properties"].as_object_mut().unwrap();
        properties.shift_remove(HEADING);
        let mut order = 1000;
        for group in ["groupcigarette", "cigarette", "cigarettesmoke", "groupaccessories", "accessory1_1", "accessory1_2"] {
            order += 1;
            if group.starts_with("group") {
                properties.insert(group.into(), serde_json::json!({ "text": group, "type": "group", "value": "" }));
            }
            properties[group]["order"] = order.into();
        }
        properties["accessory1_1"]["value"] = false.into();
        fs::write(p.wallpaper().join("project.json"), settings.to_string()).unwrap();
        p.set_accessories(&key, p.version(&key).unwrap().info.accessories).unwrap();
        assert_eq!(names(&sorted()), names(&new));
        assert_eq!(file(&p, "project.json")["general"]["properties"]["accessory1_1"]["value"], false);
    }
}
