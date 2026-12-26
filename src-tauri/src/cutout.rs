//! Image work: enlarge a picture, find its background and make the transparent character.
//! No wallpaper files are touched here.

use std::path::Path;

use image::{GrayImage, ImageDecoder, ImageReader, Rgb, RgbImage, RgbaImage};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::enlarger;
use crate::mask;
use crate::problem::{At, Problem, Result};
use crate::project::Place;

/// Size of the finished picture, plenty for a 1080-1440p screen.
const MAX_SIZE: (f64, f64) = (3400.0, 2700.0);
/// Size of the wallpaper's scene.
pub const SCREEN: (f64, f64) = (1920.0, 1080.0);
/// Close-ups are 2% wider than the screen, so cut edges stay outside.
const BLEED: f64 = 1.02;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    /// The whole body is visible.
    Full,
    /// The legs run out of the bottom of the picture.
    Legs,
    /// A close-up that fills the screen.
    Fill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Clear,
    Green,
    Flat,
    /// Not one plain color. Only some of it can be removed, the rest by hand.
    Busy,
}

/// What is behind the character, and its color.
#[derive(Debug, Clone, Copy)]
pub struct Background {
    pub kind: Kind,
    pub color: [u8; 3],
}

impl Background {
    pub fn default_limit(&self) -> u8 {
        if self.kind == Kind::Green { 60 } else { 28 }
    }
}

/// A brush line drawn by hand, in pixels of the original picture.
#[derive(Debug, Clone, Deserialize)]
pub struct Stroke {
    pub erase: bool,
    pub radius: f64,
    pub points: Vec<[f64; 2]>,
}

/// The cropped picture, before the background is removed.
#[derive(Clone)]
pub struct Cropped {
    pub plain: RgbImage,
    /// Crop box in pixels of the original picture.
    pub crop: [i64; 4],
    /// Scale from the original picture to the result.
    pub factor: f64,
}

fn round(v: f64) -> i64 {
    v.round_ties_even() as i64
}

/// Opens a picture the way it is meant to be seen (phones store the rotation separately).
pub fn open(path: &Path) -> Result<RgbaImage> {
    let mut decoder = ImageReader::open(path).at(path)?.with_guessed_format().at(path)?;
    decoder.no_limits();
    let mut decoder = decoder.into_decoder().at(path)?;
    let turn = decoder.orientation().at(path)?;
    let mut im = image::DynamicImage::from_decoder(decoder).at(path)?;
    im.apply_orientation(turn);
    Ok(im.into_rgba8())
}

pub fn alpha(im: &RgbaImage) -> GrayImage {
    GrayImage::from_raw(im.width(), im.height(), im.pixels().map(|p| p[3]).collect()).expect("size matches")
}

fn rgb(im: &RgbaImage) -> RgbImage {
    let mut out = RgbImage::new(im.width(), im.height());
    out.par_chunks_mut(3).zip(im.par_chunks(4)).for_each(|(o, i)| o.copy_from_slice(&i[..3]));
    out
}

pub fn join(plain: &RgbImage, alpha: &GrayImage) -> RgbaImage {
    let mut out = RgbaImage::new(plain.width(), plain.height());
    out.par_chunks_mut(4).zip(plain.par_chunks(3)).zip(alpha.par_iter()).for_each(|((o, p), a)| {
        o[..3].copy_from_slice(p);
        o[3] = *a;
    });
    out
}

/// Changes the alpha of a finished picture. Where it grew, the colors come from the picture with
/// its background, everything else keeps its own.
pub fn with_alpha(mut im: RgbaImage, alpha: &GrayImage, plain: &RgbImage) -> RgbaImage {
    im.par_chunks_mut(4).zip(plain.par_chunks(3)).zip(alpha.par_iter()).for_each(|((o, p), a)| {
        if *a > o[3] {
            o[..3].copy_from_slice(p);
        }
        o[3] = *a;
    });
    im
}

/// Carries a change of the finished picture over to its two layers: the one without the cigarette
/// and the cigarette alone, a square at `at` (corner and size).
pub fn follow(old: &RgbaImage, new: &RgbaImage, without: &mut RgbaImage, only: &mut RgbaImage, at: [f64; 3]) {
    let [x0, y0, _] = at.map(|n| n.round() as i64);
    for ((x, y, o), n) in old.enumerate_pixels().zip(new.pixels()) {
        if o == n {
            continue;
        }
        let (cx, cy) = (x as i64 - x0, y as i64 - y0);
        let inside = cx >= 0 && cy >= 0 && cx < only.width() as i64 && cy < only.height() as i64;
        let under = without.get_pixel_mut(x, y);
        if !inside {
            *under = *n;
            continue;
        }
        let cigarette = only.get_pixel_mut(cx as u32, cy as u32);
        if n[3] < o[3] {
            // Both layers fade together
            let fade = |a: u8| (a as f64 * n[3] as f64 / o[3] as f64).round() as u8;
            under[3] = fade(under[3]);
            cigarette[3] = fade(cigarette[3]);
        } else if n[3] > o[3] && cigarette[3] == 0 {
            *under = *n;
        }
    }
}

/// The usual one of some colors, and how many of them are close to it, from 0 to 1.
fn usual(px: &[Rgb<u8>], reach: u8) -> ([u8; 3], f64) {
    let color = [0, 1, 2].map(|c| {
        let mut v: Vec<u8> = px.iter().map(|p| p[c]).collect();
        v.sort_unstable();
        v.get(v.len() / 2).copied().unwrap_or(0)
    });
    let near = px.iter().filter(|p| close(p, color, reach)).count();
    (color, near as f64 / px.len().max(1) as f64)
}

fn close(p: &Rgb<u8>, color: [u8; 3], reach: u8) -> bool {
    (0..3).all(|c| p[c].abs_diff(color[c]) <= reach)
}

/// A picture with something plain behind the character that is not transparent, although other parts are:
/// round corners, an empty edge, or single pixels. Tells the colors where the solid part starts. `None`: what
/// is transparent is the background.
fn framed(im: &RgbaImage, small: &RgbImage) -> Option<Vec<Rgb<u8>>> {
    let (w, h) = small.dimensions();
    let solid = mask::above(&mask::average_gray(&alpha(im), (w, h)), 245);
    let (all, full) = (f64::from(w * h), mask::white(&solid) as f64);
    if all - full < 0.005 * all {
        return Some(Vec::new());
    }
    // A background fills its rectangle, a character never does
    if let Some([x0, y0, x1, y1]) = mask::bounds(&solid) {
        let (width, height) = (x1 - x0, y1 - y0);
        let filled = full / (width * height).max(1) as f64;
        if filled > 0.88 && width > 20 && height > 20 {
            // A little inside, the edge itself may be soft or a line
            let rows = (y0 + 3..y0 + 5).flat_map(|y| (x0 + 3..x1 - 3).map(move |x| (x, y)));
            let columns = (y0 + 3..y0 + height / 2).flat_map(|y| [x0 + 3, x0 + 4, x1 - 5, x1 - 4].map(|x| (x, y)));
            let at = rows.chain(columns).map(|(x, y)| (x as u32, y as u32));
            let px: Vec<Rgb<u8>> =
                at.filter(|(x, y)| solid.get_pixel(*x, *y)[0] > 0).map(|(x, y)| *small.get_pixel(x, y)).collect();
            if usual(&px, 12).1 > 0.5 || filled > 0.97 {
                return Some(px);
            }
        }
    }
    // Not the very edge, it may be soft or a line
    let inner = mask::shrink(&solid, 5);
    let deeper = mask::shrink(&inner, 5);
    let start = GrayImage::from_fn(w, h, |x, y| {
        let edge = x == 0 || y == 0 || x == w - 1 || y == h - 1;
        let on = inner.get_pixel(x, y)[0] > 0 && (edge || deeper.get_pixel(x, y)[0] == 0);
        image::Luma([if on { 255 } else { 0 }])
    });
    let px: Vec<Rgb<u8>> = small.pixels().zip(start.pixels()).filter(|(_, s)| s[0] > 0).map(|(p, _)| *p).collect();
    let (color, near) = usual(&px, 12);
    if near < 0.8 {
        return None;
    }
    // It has to fill a lot: the outline of a sticker does not
    let plain = GrayImage::from_fn(w, h, |x, y| {
        image::Luma([if solid.get_pixel(x, y)[0] > 0 && close(small.get_pixel(x, y), color, 12) { 255 } else { 0 }])
    });
    let around = mask::spread(&mask::both(&start, &plain), &plain);
    (mask::white(&around) as f64 > 0.2 * f64::from(w * h)).then_some(px)
}

/// What is behind the character, and the picture to cut it out of. `clear`: somebody said whether it is
/// transparent, else the picture tells. If it is not, it has no transparent parts anymore: they get the color of
/// the background.
pub fn behind(mut im: RgbaImage, clear: Option<bool>) -> (RgbaImage, Background) {
    let background = background(&im, clear);
    if background.kind != Kind::Clear {
        for p in im.pixels_mut().filter(|p| p[3] < 255) {
            let a = u32::from(p[3]);
            for c in 0..3 {
                p[c] = ((u32::from(p[c]) * a + u32::from(background.color[c]) * (255 - a) + 127) / 255) as u8;
            }
            p[3] = 255;
        }
    }
    (im, background)
}

fn background(im: &RgbaImage, clear: Option<bool>) -> Background {
    let nothing = Background { kind: Kind::Clear, color: [0; 3] };
    if clear == Some(true) {
        return nothing;
    }
    let k = (400.0 / im.width().max(im.height()) as f64).min(1.0);
    let side = |n: u32| ((n as f64 * k).round() as u32).max(1);
    let small = mask::average_rgb(&rgb(im), (side(im.width()), side(im.height())));
    let (w, h) = small.dimensions();
    let mut px = Vec::new();
    if im.pixels().any(|p| p[3] < 10) {
        match framed(im, &small) {
            Some(edge) => px = edge,
            None if clear.is_none() => return nothing,
            None => {}
        }
    }
    if px.is_empty() {
        // Top edge and the upper part of both sides: legs and floors are usually at the bottom
        let solid = mask::average_gray(&alpha(im), (w, h));
        let top = (0..w).flat_map(|x| [(x, 0), (x, 1)]);
        let sides = (0..h / 2).flat_map(|y| [(0, y), (1, y), (w.saturating_sub(2), y), (w - 1, y)]);
        let all = top.chain(sides).map(|(x, y)| (x.min(w - 1), y.min(h - 1)));
        px = all.filter(|(x, y)| solid.get_pixel(*x, *y)[0] > 245).map(|(x, y)| *small.get_pixel(x, y)).collect();
    }
    let (color, near) = usual(&px, 20);
    let [r, g, b] = color.map(i32::from);
    let kind = if near < 0.6 {
        Kind::Busy
    } else if r.max(g).max(b) <= 60 && (4..=24).contains(&(g - r)) && (1..=24).contains(&(b - r)) {
        Kind::Green
    } else {
        Kind::Flat
    };
    Background { kind, color }
}

/// Background = dark and greener than red. Skin, hair, lenses and outlines are reddish or neutral.
fn green_mask(im: &RgbImage, limit: u8) -> GrayImage {
    let m = mask::select(im, |r, g, b| {
        let (gr, br) = (g as i32 - r as i32, b as i32 - r as i32);
        r.max(g).max(b) <= limit && (4..=24).contains(&gr) && (1..=24).contains(&br)
    });
    mask::median(&m, 5)
}

/// Background = close to one color, and connected to the image edge or a real gap
/// (between arm and body, not a speck). `source` is the picture that was enlarged, and its part.
fn flat_mask(im: &RgbImage, source: (&RgbImage, [i64; 4]), color: [u8; 3], limit: u8) -> GrayImage {
    let m = mask::select(im, |r, g, b| {
        r.abs_diff(color[0]).max(g.abs_diff(color[1])).max(b.abs_diff(color[2])) <= limit
    });
    let m = mask::median(&m, 5);
    let k = (round(im.width().max(im.height()) as f64 / 700.0) as u32).max(1);
    let small = mask::above(&mask::average_gray(&m, (im.width() / k, im.height() / k)), 200);
    let colors = part_of(source.0, source.0.width(), source.1, small.dimensions());
    let keep = real_gaps(&colors, color, &small);
    mask::both(&m, &mask::enlarge(&mask::grow(&keep, 5), im.dimensions()))
}

/// What is connected to the image edge, and the gaps in between: there the color is as even as at the
/// edge. White clothes in front of a light background are shaded, they only come close to it.
/// `colors` is not the enlarged picture, Real-ESRGAN changes them a little in narrow gaps.
fn real_gaps(colors: &RgbImage, color: [u8; 3], close: &GrayImage) -> GrayImage {
    let off = |i: usize| (0..3).map(|c| colors.as_raw()[i * 3 + c].abs_diff(color[c])).max().unwrap_or(0);
    let mut keep = mask::keep_parts(close, |_, edge| edge);
    let mut edge: Vec<u8> = keep.as_raw().iter().enumerate().filter(|(_, m)| **m > 0).map(|(i, _)| off(i)).collect();
    edge.sort_unstable();
    let even = edge.get(edge.len() * 9 / 10).map_or(u8::MAX, |n| n.saturating_add(4));
    for part in mask::parts(close) {
        let same = part.iter().filter(|i| off(**i) <= even).count();
        if keep.as_raw()[part[0]] == 0 && part.len() >= 40 && same * 2 >= part.len() {
            part.into_iter().for_each(|i| keep.as_mut()[i] = 255);
        }
    }
    keep
}

/// The nearly black shadow on a dark green floor: too dark for `green_mask`, but still never
/// reddish like outlines and lenses. It starts where the shadow is clearly greenish and wider than
/// a line, and spreads through black that touches it.
fn shadow_mask(im: &RgbImage, color: [u8; 3]) -> GrayImage {
    let limit = color.into_iter().max().unwrap_or(0) as f64 * 0.85;
    let dark = move |r: u8, g: u8, b: u8| r.max(g).max(b) as f64 <= limit;
    let black = mask::select(im, |r, g, b| dark(r, g, b) && r <= g && r <= b);
    let cool = mask::select(im, |r, g, b| dark(r, g, b) && g >= r.saturating_add(2) && b >= r.saturating_add(2));
    let small = |m: &GrayImage| mask::above(&mask::average_gray(m, (im.width() / 3, im.height() / 3)), 127);
    let start = mask::grow(&mask::shrink(&small(&cool), 5), 5);
    let reach = mask::spread(&start, &small(&black));
    mask::both(&black, &mask::enlarge(&mask::grow(&reach, 5), im.dimensions()))
}

fn background_mask(im: &RgbImage, source: (&RgbImage, [i64; 4]), bg: &Background, limit: u8) -> GrayImage {
    if bg.kind == Kind::Green { green_mask(im, limit) } else { flat_mask(im, source, bg.color, limit) }
}

/// Clears loose leftovers (outlines of sheets, specks).
fn drop_crumbs(alpha: &GrayImage) -> GrayImage {
    let small = mask::above(&mask::average_gray(alpha, (alpha.width() / 4, alpha.height() / 4)), 20);
    let keep = mask::keep_parts(&small, |area, _| area >= 400);
    mask::both(alpha, &mask::enlarge(&mask::grow(&keep, 3), alpha.dimensions()))
}

/// White where the character is, in the size of the picture.
fn solid(im: &RgbaImage, bg: &Background, limit: u8) -> GrayImage {
    if bg.kind == Kind::Clear {
        return mask::above(&alpha(im), 128);
    }
    let colors = rgb(im);
    let all = [0, 0, im.width().into(), im.height().into()];
    mask::shrink(&mask::invert(&background_mask(&colors, (&colors, all), bg, limit)), 5)
}

/// Is the character cut off at the sides (close-up) or at the bottom?
pub fn guess_size(im: &RgbaImage, bg: &Background) -> Size {
    if bg.kind == Kind::Busy {
        return Size::Full;
    }
    let m = solid(im, bg, bg.default_limit());
    let (w, h) = m.dimensions();
    let column = |x: u32| (0..h).filter(|y| m.get_pixel(x, *y)[0] == 255).count() as f64 / h as f64;
    let bottom = (0..w).filter(|x| m.get_pixel(*x, h - 1)[0] == 255).count() as f64 / w as f64;
    if column(0) > 0.03 || column(w - 1) > 0.03 {
        Size::Fill
    } else if bottom > 0.03 {
        Size::Legs
    } else {
        Size::Full
    }
}

/// 4x with Real-ESRGAN. It writes an empty picture for transparent input, so it only gets the
/// colors; the transparency is added again when cutting out.
pub fn enlarge(src: &RgbaImage, dst: &Path) -> Result<()> {
    if !enlarger::ready() {
        return Err(Problem::new("enlargerMissing", ""));
    }
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("in.png");
    without_alpha(src).save(&input)?;
    enlarger::run(&input, dst)
}

/// 4x without Real-ESRGAN. Softer, but works on every PC.
pub fn enlarge_softly(src: &RgbaImage, dst: &Path) -> Result<()> {
    let (w, h) = src.dimensions();
    let large = mask::lanczos_rgb(&without_alpha(src), [0.0, 0.0, w.into(), h.into()], (w * 4, h * 4));
    Ok(large.save(dst)?)
}

/// Has enough pixels already: four times as many would only take minutes and gigabytes.
pub fn large_enough(src: &RgbaImage, crop: [i64; 4]) -> bool {
    factor(crop) <= 1.0 || src.width() as u64 * src.height() as u64 > 16_000_000
}

/// The colors alone, transparent parts are dark.
pub fn without_alpha(src: &RgbaImage) -> RgbImage {
    let mut flat = RgbImage::new(src.width(), src.height());
    for (o, i) in flat.pixels_mut().zip(src.pixels()) {
        let a = i[3] as u32;
        *o = Rgb([(0, 30), (1, 20), (2, 22)].map(|(c, back)| ((i[c] as u32 * a + back * (255 - a) + 127) / 255) as u8));
    }
    flat
}

/// The part of the picture that is used.
pub fn find_crop(src: &RgbaImage, bg: &Background, size: Size, limit: u8) -> Result<[i64; 4]> {
    let (w, h) = (src.width() as i64, src.height() as i64);
    let [x0, y0, x1, y1] = mask::bounds(&solid(src, bg, limit)).ok_or(Problem::new("nothingLeft", ""))?;
    if size == Size::Fill {
        // Full width, and only as much height as the screen shows
        let shown = round(y0 as f64 + SCREEN.1 / (SCREEN.0 * BLEED / w as f64) + 30.0);
        return Ok([0, (y0 - 30).max(0), w, h.min(shown)]);
    }
    Ok([(x0 - 12).max(0), (y0 - 12).max(0), w.min(x1 + 12), h.min(y1 + 12)])
}

/// Scale from the original picture to the finished one.
pub fn factor([x0, y0, x1, y1]: [i64; 4]) -> f64 {
    (MAX_SIZE.0 / (x1 - x0) as f64).min(MAX_SIZE.1 / (y1 - y0) as f64).min(4.0)
}

/// Cuts the part out of the enlarged picture, in the final size. `width` is the one of the original.
pub fn crop_enlarged(big: &RgbImage, width: u32, crop: [i64; 4]) -> Cropped {
    let [x0, y0, x1, y1] = crop;
    let (w, h) = ((x1 - x0) as f64, (y1 - y0) as f64);
    let factor = factor(crop);
    let to = [w, h].map(|n| round(n * factor).max(1) as u32);
    let to = (to[0], to[1]);
    Cropped { plain: part_of(big, width, crop, to), crop, factor }
}

/// The crop box of the enlarged picture, resized to `to`. `width` is the one of the original.
pub fn part_of(big: &RgbImage, width: u32, crop: [i64; 4], to: (u32, u32)) -> RgbImage {
    let k = f64::from(big.width() / width);
    let [x, y, w, h] = [crop[0], crop[1], crop[2] - crop[0], crop[3] - crop[1]].map(|n| n as f64 * k);
    mask::lanczos_rgb(big, [x, y, w, h], to)
}

/// The screen, `width` pixels wide: a picture at its place on a plain color.
pub fn photo(im: &RgbaImage, place: Place, color: [u8; 3], width: u32) -> RgbImage {
    let k = f64::from(width) / SCREEN.0;
    let mut screen = RgbImage::from_pixel(width, round(SCREEN.1 * k) as u32, Rgb(color));
    // One pixel of the picture on the screen, and the corner of the picture
    let n = place.scale * k;
    let (w, h) = (f64::from(im.width()), f64::from(im.height()));
    let (left, top) = (place.x * k - w * n / 2.0, (SCREEN.1 - place.y) * k - h * n / 2.0);
    // Only the visible part is resized
    let visible = |start: f64, size: f64, end: u32| (start.round().max(0.0), (start + size * n).round().min(end.into()));
    let ((x0, x1), (y0, y1)) = (visible(left, w, screen.width()), visible(top, h, screen.height()));
    if x1 <= x0 || y1 <= y0 {
        return screen;
    }
    let part = |from: f64, to: f64, start: f64, size: f64| {
        let first = ((from - start) / n).clamp(0.0, size);
        (first, ((to - start) / n).clamp(first, size) - first)
    };
    let ((x, across), (y, down)) = (part(x0, x1, left, w), part(y0, y1, top, h));
    let shown = mask::lanczos_rgba(im, [x, y, across, down], ((x1 - x0) as u32, (y1 - y0) as u32));
    for (px, py, over) in shown.enumerate_pixels() {
        let under = screen.get_pixel_mut(px + x0 as u32, py + y0 as u32);
        let a = u32::from(over[3]);
        for c in 0..3 {
            under[c] = ((u32::from(over[c]) * a + u32::from(under[c]) * (255 - a) + 127) / 255) as u8;
        }
    }
    screen
}

/// Transparency of the finished picture.
pub fn cut(src: &RgbaImage, bg: &Background, part: &Cropped, limit: u8, shadow: bool) -> Result<GrayImage> {
    let out = match bg.kind {
        Kind::Clear => {
            let [x0, y0, x1, y1] = part.crop.map(|v| v as f64);
            mask::lanczos_gray(&alpha(src), [x0, y0, x1 - x0, y1 - y0], part.plain.dimensions())
        }
        _ => {
            let mut m = background_mask(&part.plain, (&rgb(src), part.crop), bg, limit);
            if shadow && bg.kind == Kind::Green {
                m = mask::median(&mask::either(&m, &shadow_mask(&part.plain, bg.color)), 5);
            }
            drop_crumbs(&mask::invert(&mask::soften(&mask::grow(&m, 3), 0.8)))
        }
    };
    if mask::bounds(&out).is_none() {
        return Err(Problem::new("nothingLeft", ""));
    }
    Ok(out)
}

/// Applies the brush lines drawn by hand. `limit` is the most that "bring back" may restore:
/// nothing exists behind a picture that was already transparent.
pub fn retouch(alpha: &mut GrayImage, strokes: &[Stroke], crop: [i64; 4], factor: f64, most: Option<&GrayImage>) {
    let (w, h) = (alpha.width() as f64, alpha.height() as f64);
    for s in strokes {
        let r = s.radius * factor;
        let points: Vec<[f64; 2]> =
            s.points.iter().map(|p| [(p[0] - crop[0] as f64) * factor, (p[1] - crop[1] as f64) * factor]).collect();
        // How much of a pixel the line covers. Whole line first: overlapping pieces must not add up
        let mut cover = std::collections::HashMap::<(u32, u32), f64>::new();
        for i in 0..points.len() {
            let (a, b) = (points[i.saturating_sub(1)], points[i]);
            if r < 0.75 {
                // Very thin: whole pixels, with nothing around them
                let (a, b) = (a.map(f64::floor), b.map(f64::floor));
                let steps = (b[0] - a[0]).abs().max((b[1] - a[1]).abs());
                for k in 0..=steps as u32 {
                    let part = if steps > 0.0 { f64::from(k) / steps } else { 0.0 };
                    let [x, y] = [0, 1].map(|n| (a[n] + (b[n] - a[n]) * part + 0.5).floor());
                    if x >= 0.0 && y >= 0.0 && x < w && y < h {
                        cover.insert((x as u32, y as u32), 1.0);
                    }
                }
                continue;
            }
            let reach = |lo: f64, hi: f64, max: f64| {
                ((lo - r - 1.0).clamp(0.0, max) as u32, (hi + r + 2.0).clamp(0.0, max) as u32)
            };
            let ((x0, x1), (y0, y1)) = (reach(a[0].min(b[0]), a[0].max(b[0]), w), reach(a[1].min(b[1]), a[1].max(b[1]), h));
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let long = dx * dx + dy * dy;
            for y in y0..y1 {
                for x in x0..x1 {
                    let (px, py) = (x as f64 + 0.5 - a[0], y as f64 + 0.5 - a[1]);
                    let t = if long > 0.0 { ((px * dx + py * dy) / long).clamp(0.0, 1.0) } else { 0.0 };
                    let c = r + 0.5 - (px - t * dx).hypot(py - t * dy);
                    if c > 0.0 {
                        let old = cover.entry((x, y)).or_insert(0.0);
                        *old = old.max(c.min(1.0));
                    }
                }
            }
        }
        for ((x, y), c) in cover {
            let old = alpha.get_pixel(x, y)[0] as f64;
            let goal = if s.erase { 0.0 } else { most.map_or(255.0, |m| m.get_pixel(x, y)[0] as f64).max(old) };
            alpha.get_pixel_mut(x, y)[0] = (old + (goal - old) * c).round() as u8;
        }
    }
}

/// Column of the centre of visual mass, not of the outline: stretched legs would push the body
/// off centre.
pub fn mass_center(alpha: &GrayImage) -> f64 {
    let columns = mask::average_gray(alpha, (alpha.width(), 1));
    let sum: f64 = columns.iter().map(|v| *v as f64).sum();
    columns.iter().enumerate().map(|(i, v)| i as f64 * *v as f64).sum::<f64>() / sum.max(1.0)
}

/// What can be seen of a finished picture: left, top, right and bottom of it.
pub fn seen(alpha: &GrayImage) -> [i64; 4] {
    mask::bounds(&mask::above(alpha, 128)).unwrap_or([0, 0, i64::from(alpha.width()), i64::from(alpha.height())])
}

/// Where a finished picture goes on the screen.
pub fn auto_place(alpha: &GrayImage, size: Size) -> Place {
    let (w, h) = (alpha.width() as f64, alpha.height() as f64);
    let [x0, y0, x1, y1] = seen(alpha).map(|v| v as f64);
    if size == Size::Fill {
        let scale = SCREEN.0 * BLEED / w;
        return Place { x: SCREEN.0 / 2.0, y: SCREEN.1 - 20.0 + (y0 - h / 2.0) * scale, scale };
    }
    // The whole body reaches from the upper to the lower edge, legs end just below the screen
    let (mut height, mut top) = if size == Size::Legs { (1065.0, 25.0) } else { (SCREEN.1, 0.0) };
    if size == Size::Full && (x1 - x0) * height / (y1 - y0) > 1400.0 {
        // Wide poses: limit the width, centre vertically
        height = 1400.0 * (y1 - y0) / (x1 - x0);
        top = (SCREEN.1 - height) / 2.0;
    }
    let scale = height / (y1 - y0);
    Place {
        x: SCREEN.0 / 2.0 - (mass_center(alpha) - w / 2.0) * scale,
        y: SCREEN.1 - top + (y0 - h / 2.0) * scale,
        scale,
    }
}

/// Transparency of a finished picture on disk.
pub fn alpha_of(path: &Path) -> Result<GrayImage> {
    Ok(alpha(&open(path)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Outside of the cigarette's square the layer below equals the new picture. Inside, erasing
    /// fades both layers and the cigarette never gets into the layer below.
    #[test]
    fn a_thin_line_changes_only_the_pixels_below_it() {
        let mut alpha = GrayImage::from_pixel(8, 8, image::Luma([255]));
        let line = |points: Vec<[f64; 2]>| Stroke { erase: true, radius: 0.1, points };
        retouch(&mut alpha, &[line(vec![[1.9, 1.1]]), line(vec![[3.2, 4.8], [6.7, 4.1]])], [0, 0, 8, 8], 1.0, None);
        let empty: Vec<_> = alpha.enumerate_pixels().filter(|p| p.2.0 != [255]).map(|(x, y, p)| (x, y, p.0[0])).collect();
        assert_eq!(empty, [(1, 1, 0), (3, 4, 0), (4, 4, 0), (5, 4, 0), (6, 4, 0)]);
    }

    #[test]
    fn photo_shows_the_picture_at_its_place() {
        let (red, green) = (image::Rgba([255, 0, 0, 255]), Rgb([10, 200, 30]));
        let im = RgbaImage::from_pixel(100, 50, red);
        // 200x100 in the middle of the scene, so 400x200 in the middle of a 4K photo
        let photo = photo(&im, Place { x: 960.0, y: 540.0, scale: 2.0 }, green.0, 3840);
        assert_eq!(photo.dimensions(), (3840, 2160));
        let count = photo.pixels().filter(|p| **p == Rgb([255, 0, 0])).count();
        assert_eq!(count, 400 * 200);
        assert_eq!((*photo.get_pixel(1720, 980), *photo.get_pixel(1719, 980)), (Rgb([255, 0, 0]), green));
        // Half outside at the top right: y points up
        let edge = super::photo(&im, Place { x: 1920.0, y: 1080.0, scale: 1.0 }, green.0, 1920);
        assert_eq!(edge.pixels().filter(|p| **p == Rgb([255, 0, 0])).count(), 50 * 25);
        assert_eq!(*edge.get_pixel(1919, 0), Rgb([255, 0, 0]));
        // Completely outside
        let none = super::photo(&im, Place { x: -500.0, y: 540.0, scale: 1.0 }, green.0, 1920);
        assert!(none.pixels().all(|p| *p == green));
    }

    #[test]
    fn a_background_is_told_from_nothing() {
        let (skin, sky, none) = ([230, 180, 160, 255], [90, 140, 200, 255], [0; 4]);
        let inside = |x: u32, y: u32, r: i32| {
            let away = |n: u32, middle: f64, half: i32| ((f64::from(n) - middle) / f64::from(half + r)).powi(2);
            away(x, 150.0, 60) + away(y, 210.0, 150) < 1.0
        };
        let of = |color: &dyn Fn(u32, u32) -> [u8; 4]| RgbaImage::from_fn(300, 400, |x, y| image::Rgba(color(x, y)));
        // Shades, so that the figure is not one plain color
        let figure = |x: u32, y: u32| [skin[0], (120 + y / 4) as u8, (60 + x / 2) as u8, 255];
        let on = |x: u32, y: u32, back: [u8; 4]| if inside(x, y, 0) { figure(x, y) } else { back };
        let kind = |im: RgbaImage, clear| behind(im, clear).1.kind;
        assert_eq!(kind(of(&|x, y| on(x, y, none)), None), Kind::Clear);
        assert_eq!(kind(of(&|x, y| on(x, y, sky)), None), Kind::Flat);
        // A sticker has a white outline, with nothing around it
        let sticker = of(&|x, y| if inside(x, y, 0) { figure(x, y) } else if inside(x, y, 8) { [255; 4] } else { none });
        assert_eq!(kind(sticker, None), Kind::Clear);
        // One empty pixel, round corners, an empty edge: there is still a background
        let corner = |x: u32, y: u32| x.min(299 - x) + y.min(399 - y) < 40;
        let edge = |x: u32, y: u32| x < 20 || y < 25 || x > 285 || y > 390;
        let empty: [&dyn Fn(u32, u32) -> bool; 3] = [&|x, y| (x, y) == (0, 0), &corner, &edge];
        for (n, empty) in empty.into_iter().enumerate() {
            let im = of(&|x, y| if empty(x, y) { none } else { on(x, y, sky) });
            assert_eq!(kind(im.clone(), Some(true)), Kind::Clear);
            let (im, bg) = behind(im, None);
            assert_eq!((bg.kind, bg.color), (Kind::Flat, [90, 140, 200]), "{n}");
            assert!(im.pixels().all(|p| p[3] == 255));
            let part = Cropped { plain: without_alpha(&im), crop: [0, 0, 300, 400], factor: 1.0 };
            let alpha = cut(&im, &bg, &part, bg.default_limit(), true).unwrap();
            for (x, y, a) in alpha.enumerate_pixels() {
                assert!(inside(x, y, 4) || a[0] == 0, "{n}: {x} {y}");
                assert!(!inside(x, y, -6) || a[0] == 255, "{n}: {x} {y}");
            }
        }
        // Somebody said that it is not transparent, although it looks like it
        assert_ne!(kind(of(&|x, y| on(x, y, none)), Some(false)), Kind::Clear);
    }

    #[test]
    fn light_clothes_stay_and_gaps_do_not() {
        // A dark figure on a light gray, with a shirt that is nearly the same and a gap beside the arm
        let within = |x: u32, y: u32, [a, b, c, d]: [u32; 4]| (a..c).contains(&x) && (b..d).contains(&y);
        let im = RgbaImage::from_fn(700, 900, |x, y| {
            let color = match () {
                () if within(x, y, [250, 300, 420, 480]) => { let n = 214 + (x / 9 + y / 9) as u8 % 16; [n, n, n + 4] }
                () if within(x, y, [460, 300, 500, 500]) => [236, 240, 238],
                () if within(x, y, [200, 100, 540, 800]) => [90, 60, 70],
                () => [236, 240, 238],
            };
            image::Rgba([color[0], color[1], color[2], 255])
        });
        let (im, bg) = behind(im, None);
        assert_eq!(bg.kind, Kind::Flat);
        let part = Cropped { plain: without_alpha(&im), crop: [0, 0, 700, 900], factor: 1.0 };
        let alpha = cut(&im, &bg, &part, bg.default_limit(), true).unwrap();
        let shown = |x: u32, y: u32| alpha.get_pixel(x, y)[0];
        assert_eq!([shown(330, 390), shown(270, 320), shown(230, 700)], [255; 3]);
        assert_eq!([shown(480, 400), shown(50, 400)], [0; 2]);
    }

    /// Every step for pictures nobody expects: they may be refused, but must not crash.
    #[test]
    fn odd_pictures_do_no_harm() {
        let (green, gray) = ([22, 33, 29, 255], [128, 128, 128, 255]);
        let sizes = [(1, 1), (1, 700), (700, 1), (2, 3), (3, 2), (5, 5), (4000, 2), (1, 9000), (37, 1500), (300, 200)];
        for (w, h) in sizes {
            // Plain, with something in the middle, something that fills everything, noise, transparent
            let middle = |x: u32, y: u32| x >= w / 3 && x <= w * 2 / 3 && y >= h / 3 && y <= h * 2 / 3;
            let noise = |x: u32, y: u32| (x.wrapping_mul(7919) ^ y.wrapping_mul(104_729)).wrapping_mul(2_654_435_761).to_be_bytes();
            let skin = image::Rgba([230, 180, 160, 255]);
            let pictures = [
                RgbaImage::from_pixel(w, h, image::Rgba(green)),
                RgbaImage::from_fn(w, h, |x, y| if middle(x, y) { skin } else { image::Rgba(green) }),
                RgbaImage::from_fn(w, h, |x, y| if middle(x, y) { skin } else { image::Rgba(gray) }),
                RgbaImage::from_fn(w, h, |x, y| { let [r, g, b, _] = noise(x, y); image::Rgba([r, g, b, 255]) }),
                RgbaImage::new(w, h),
                RgbaImage::from_fn(w, h, |x, y| if middle(x, y) { skin } else { image::Rgba([0; 4]) }),
            ];
            let dir = tempfile::tempdir().unwrap();
            for (n, im) in pictures.iter().enumerate() {
                let bg = background(im, None);
                guess_size(im, &bg);
                let path = dir.path().join("large.png");
                enlarge_softly(im, &path).unwrap();
                let large = image::DynamicImage::from(open(&path).unwrap()).into_rgb8();
                for size in [Size::Full, Size::Legs, Size::Fill] {
                    let Ok(crop) = find_crop(im, &bg, size, bg.default_limit()) else { continue };
                    let part = crop_enlarged(&large, w, crop);
                    let same = crop_enlarged(&without_alpha(im), w, crop);
                    assert_eq!(part.plain.dimensions(), same.plain.dimensions());
                    let Ok(mut alpha) = cut(im, &bg, &part, bg.default_limit(), true) else { continue };
                    let line = Stroke { erase: true, radius: 2.0, points: vec![[0.0, 0.0], [f64::from(w), f64::from(h)]] };
                    retouch(&mut alpha, &[line], crop, part.factor, None);
                    let place = auto_place(&alpha, size);
                    let good = [place.x, place.y, place.scale].iter().all(|n| n.is_finite());
                    assert!(good && mass_center(&alpha).is_finite(), "{w}x{h}, picture {n}: {place:?}");
                    photo(&join(&part.plain, &alpha), place, [0; 3], 1920);
                }
            }
        }
    }

    #[test]
    fn a_whole_body_fills_the_height_of_the_screen() {
        let mut alpha = GrayImage::new(300, 1000);
        for (x, y) in (100..250).flat_map(|x| (20..980).map(move |y| (x, y))) {
            alpha.put_pixel(x, y, image::Luma([255]));
        }
        let place = auto_place(&alpha, Size::Full);
        let top = place.y + (500.0 - 20.0) * place.scale;
        let bottom = place.y - (980.0 - 500.0) * place.scale;
        assert!((top - SCREEN.1).abs() < 1.5 && bottom.abs() < 1.5, "{place:?}");
    }

    #[test]
    fn layers_follow_an_edit() {
        let px = image::Rgba;
        let mut old = RgbaImage::from_pixel(4, 1, px([10, 10, 10, 200]));
        old.put_pixel(3, 0, px([90, 0, 0, 0]));
        let (mut without, mut only) = (old.clone(), RgbaImage::new(2, 1));
        only.put_pixel(0, 0, px([255, 255, 255, 100]));
        let mut new = old.clone();
        new.put_pixel(0, 0, px([1, 2, 3, 255]));
        new.put_pixel(2, 0, px([10, 10, 10, 100]));
        new.put_pixel(3, 0, px([7, 7, 7, 255]));
        follow(&old, &new, &mut without, &mut only, [2.0, 0.0, 2.0]);
        assert_eq!(*without.get_pixel(0, 0), px([1, 2, 3, 255]));
        assert_eq!(*without.get_pixel(1, 0), px([10, 10, 10, 200]));
        assert_eq!((without.get_pixel(2, 0)[3], only.get_pixel(0, 0)[3]), (100, 50));
        assert_eq!(*without.get_pixel(3, 0), px([7, 7, 7, 255]));
    }
}
