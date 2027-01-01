//! Finds everything that makes a character move on its picture: body, eyes and hair.
//!
//! Three small neural networks tell where the face, 28 points of the face and 26 points of the body
//! are, see `models.rs`. The exact line of the lashes and the hair are then looked for in the picture.
//! It works for every pose; what is not sure is told in `Found::unsure`, so the user can look there.

use image::{GrayImage, Luma, RgbaImage, imageops};
use rten::Model;
use rten_tensor::{NdTensor, NdTensorView, prelude::*};
use serde::Serialize;

use crate::mask;
use crate::models::Models;
use crate::motion::{Blink, Eye, Hair, Motion, Part, Point, dot, length, middle, minus};
use crate::problem::{Problem, Result};
use crate::project::{Project, Version};

/// A place on the picture and how sure it is, 0 to 1.
type Mark = (Point, f64);

/// What the networks were trained with.
const MEAN: [f32; 3] = [123.675, 116.28, 103.53];
const RANGE: [f32; 3] = [58.395, 57.12, 57.375];
/// Points that are less sure than this are not used.
const SURE: f64 = 0.4;

// Points of the body
const NOSE: usize = 0;
const SHOULDERS: [usize; 2] = [5, 6];
const HIPS: [usize; 2] = [11, 12];
const KNEES: [usize; 2] = [13, 14];
const ANKLES: [usize; 2] = [15, 16];
const HEAD: usize = 17;
const NECK: usize = 18;
/// Points of the face, for the eye at the left and the one at the right of the picture: upper lid from
/// left to right, then the lower one.
const EYES: [[usize; 6]; 2] = [[11, 12, 13, 14, 15, 16], [17, 18, 19, 20, 21, 22]];
const MOUTH: [usize; 4] = [24, 25, 26, 27];
const BROWS: [usize; 6] = [5, 6, 7, 8, 9, 10];
/// The same points of the mirrored face.
const MIRRORED: [usize; 28] =
    [4, 3, 2, 1, 0, 10, 9, 8, 7, 6, 5, 19, 18, 17, 22, 21, 20, 13, 12, 11, 16, 15, 14, 23, 26, 25, 24, 27];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Unsure {
    Body,
    Eyes,
    Hair,
}

pub struct Found {
    pub motion: Motion,
    /// Half the size of the picture, like the painted hair.
    pub hair: GrayImage,
    /// Where the user should have a look.
    pub unsure: Vec<Unsure>,
}

/// Which part of the picture a network sees: a square or rectangle that can be turned.
#[derive(Clone, Copy)]
struct Window {
    middle: Point,
    /// Pixels of the input per pixel of the picture.
    scale: f64,
    /// Direction of "right".
    right: Point,
    size: [usize; 2],
}

impl Window {
    fn upright(middle: Point, scale: f64, size: [usize; 2]) -> Self {
        Self { middle, scale, right: [1.0, 0.0], size }
    }
    /// From the input to the picture.
    fn back(&self, p: Point) -> Point {
        let [x, y] = [0, 1].map(|i| (p[i] - self.size[i] as f64 / 2.0) / self.scale);
        let [c, s] = self.right;
        [self.middle[0] + x * c - y * s, self.middle[1] + x * s + y * c]
    }
}

/// The picture in smaller sizes, so that nothing between the pixels is lost.
struct Sizes(Vec<RgbaImage>);

impl Sizes {
    fn new(picture: &RgbaImage) -> Self {
        let mut all = vec![picture.clone()];
        while let Some(last) = all.last().filter(|p| p.width().min(p.height()) > 200) {
            all.push(imageops::resize(last, last.width() / 2, last.height() / 2, imageops::FilterType::Triangle));
        }
        Self(all)
    }
    /// What is in the window, on a light gray background.
    fn input(&self, window: &Window, mean: [f32; 3], range: [f32; 3], mirror: bool) -> NdTensor<f32, 4> {
        let step = ((1.0 / window.scale).log2().floor().max(0.0) as usize).min(self.0.len() - 1);
        let picture = &self.0[step];
        let part = f64::from(picture.width()) / f64::from(self.0[0].width());
        let [w, h] = window.size;
        let mut out = NdTensor::zeros([1, 3, h, w]);
        for y in 0..h {
            for x in 0..w {
                let from = if mirror { w - 1 - x } else { x };
                let at = window.back([from as f64 + 0.5, y as f64 + 0.5]).map(|n| n * part - 0.5);
                let color = smooth(picture, at);
                for i in 0..3 {
                    out[[0, i, y, x]] = (color[i] - mean[i]) / range[i];
                }
            }
        }
        out
    }
}

/// The color between the pixels, on light gray.
fn smooth(picture: &RgbaImage, [x, y]: Point) -> [f32; 3] {
    let (left, top) = (x.floor(), y.floor());
    let mut color = [0.0; 3];
    for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        let (px, py) = (left + dx, top + dy);
        let weight = ((1.0 - (x - px).abs()) * (1.0 - (y - py).abs())) as f32;
        let inside = px >= 0.0 && py >= 0.0;
        let pixel = inside.then(|| picture.get_pixel_checked(px as u32, py as u32)).flatten().map_or([0; 4], |p| p.0);
        let filled = f32::from(pixel[3]) / 255.0;
        for i in 0..3 {
            color[i] += weight * (f32::from(pixel[i]) * filled + 200.0 * (1.0 - filled));
        }
    }
    color
}

fn broken(e: impl std::fmt::Display) -> Problem {
    Problem::new("finderFailed", e)
}

fn run<const N: usize>(model: &Model, input: &NdTensor<f32, 4>) -> Result<Vec<NdTensor<f32, N>>> {
    let id = *model.input_ids().first().ok_or_else(|| broken("no input"))?;
    let out = model.run(vec![(id, input.view().into())], model.output_ids(), None).map_err(broken)?;
    out.into_iter().map(|v| v.try_into().map_err(|_| broken("unexpected output"))).collect()
}

/// Middle and size of the face, and how sure it is.
fn find_face(model: &Model, sizes: &Sizes) -> Result<Option<(Point, f64, f64)>> {
    let (w, h) = (f64::from(sizes.0[0].width()), f64::from(sizes.0[0].height()));
    let scale = 640.0 / w.max(h);
    let size = [w, h].map(|n| ((n * scale / 32.0).ceil() * 32.0) as usize);
    let window = Window::upright([w / 2.0, h / 2.0], scale, size);
    let out = run::<3>(model, &sizes.input(&window, [0.0; 3], [255.0; 3], false))?;
    let out = out.first().ok_or_else(|| broken("no output"))?;
    // The largest face counts more, there may be others in the background or on clothes
    let weight = |i: usize| f64::from(out[[0, 4, i]]) * f64::from(out[[0, 2, i]] * out[[0, 3, i]]).sqrt();
    let best = (0..out.size(2)).filter(|&i| out[[0, 4, i]] > 0.25).max_by(|&a, &b| weight(a).total_cmp(&weight(b)));
    Ok(best.map(|i| {
        let [x, y, w, h, sure] = [0, 1, 2, 3, 4].map(|k| f64::from(out[[0, k, i]]));
        (window.back([x, y]), w.max(h) / scale, sure)
    }))
}

/// The highest spot of a heat map, between its pixels.
fn peak(map: &NdTensorView<f32, 2>) -> Mark {
    let (h, w) = (map.size(0) as i32, map.size(1) as i32);
    let value = |x: i32, y: i32| if (0..w).contains(&x) && (0..h).contains(&y) { f64::from(map[[y as usize, x as usize]]) } else { 0.0 };
    let spots = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
    let (x, y) = spots.max_by(|a, b| value(a.0, a.1).total_cmp(&value(b.0, b.1))).unwrap_or_default();
    let mut sum = [0.0, 0.0, 1e-9];
    for (px, py) in (-2..=2).flat_map(|dy| (-2..=2).map(move |dx| (x + dx, y + dy))) {
        let weight = value(px, py).max(0.0);
        sum = [sum[0] + weight * f64::from(px), sum[1] + weight * f64::from(py), sum[2] + weight];
    }
    ([sum[0] / sum[2] + 0.5, sum[1] / sum[2] + 0.5], value(x, y))
}

/// 28 points of the face, from two looks: the second one turns it upright.
fn find_marks(model: &Model, sizes: &Sizes, face: Point, size: f64) -> Result<Vec<Mark>> {
    const INPUT: usize = 256;
    let mut window = Window::upright(face, INPUT as f64 / (size * 1.25), [INPUT; 2]);
    let mut marks = Vec::new();
    for look in 0..2 {
        let straight = run::<4>(model, &sizes.input(&window, MEAN, RANGE, false))?;
        let mirrored = run::<4>(model, &sizes.input(&window, MEAN, RANGE, true))?;
        let (Some(straight), Some(mirrored)) = (straight.first(), mirrored.first()) else { return Err(broken("no output")) };
        let (h, w) = (straight.size(2), straight.size(3));
        marks = (0..MIRRORED.len())
            .map(|i| {
                let both = NdTensor::from_fn([h, w], |[y, x]| {
                    (straight[[0, i, y, x]] + mirrored[[0, MIRRORED[i], y, w - 1 - x]]) / 2.0
                });
                let (at, sure) = peak(&both.view());
                (window.back(at.map(|n| n * INPUT as f64 / w as f64)), sure)
            })
            .collect();
        if look == 0 {
            let eye = |e: usize| middle(marks[EYES[e][0]].0, marks[EYES[e][2]].0);
            let line = minus(eye(1), eye(0));
            let known = EYES.iter().flatten().all(|&i| marks[i].1 > SURE);
            if known && length(line) > 1.0 {
                window.right = line.map(|n| n / length(line));
            }
        }
    }
    Ok(marks)
}

/// 26 points of the body. The character is already cut out, so it is known where it is.
fn find_body(model: &Model, sizes: &Sizes, [left, top, right, bottom]: [f64; 4]) -> Result<Vec<Mark>> {
    const INPUT: [usize; 2] = [192, 256];
    let (w, h) = ((right - left) * 1.25, (bottom - top) * 1.25);
    let scale = (INPUT[0] as f64 / w).min(INPUT[1] as f64 / h);
    let window = Window::upright([(left + right) / 2.0, (top + bottom) / 2.0], scale, INPUT);
    let out = run::<3>(model, &sizes.input(&window, MEAN, RANGE, false))?;
    let [xs, ys] = &out[..] else { return Err(broken("no output")) };
    let best = |all: &NdTensor<f32, 3>, i: usize| {
        let highest = (0..all.size(2)).max_by(|&a, &b| all[[0, i, a]].total_cmp(&all[[0, i, b]])).unwrap_or(0);
        (highest as f64 / 2.0, f64::from(all[[0, i, highest]]))
    };
    Ok((0..xs.size(1))
        .map(|i| {
            let ((x, a), (y, b)) = (best(xs, i), best(ys, i));
            (window.back([x, y]), a.min(b))
        })
        .collect())
}

/// Where the character is on the picture.
fn filled(picture: &RgbaImage) -> Option<[f64; 4]> {
    let alpha = GrayImage::from_fn(picture.width(), picture.height(), |x, y| Luma([picture.get_pixel(x, y).0[3]]));
    mask::bounds(&mask::above(&alpha, 128)).map(|b| b.map(|n| n as f64))
}

/// A place between a and b.
fn between(a: Point, b: Point, part: f64) -> Point {
    [0, 1].map(|i| a[i] + (b[i] - a[i]) * part)
}

struct Body {
    feet: Point,
    /// Only if it stands: when it sits, the line ends right below the hips.
    knees: Option<Point>,
    hips: Option<Point>,
    waist: Point,
    chest: Point,
    neck: Point,
    width: f64,
    /// Where the line across the chest points to, in radians.
    angle: f64,
    /// How strong it sways: less for close-ups, and not at all if it lies.
    sway: f64,
    legs: f64,
    breathing: f64,
    sure: bool,
}

/// `scale` is how large the picture is on the screen, `face` the size of the face.
fn body_of(joints: &[Mark], [_, _, _, bottom]: [f64; 4], face: Option<(Point, f64)>, scale: f64) -> Body {
    let pair = |[a, b]: [usize; 2]| (middle(joints[a].0, joints[b].0), joints[a].1.min(joints[b].1));
    let (shoulders, seen) = pair(SHOULDERS);
    let neck = if joints[NECK].1 > SURE { joints[NECK].0 } else { between(shoulders, joints[NOSE].0, 0.3) };
    let across = length(minus(joints[SHOULDERS[0]].0, joints[SHOULDERS[1]].0));
    let (hips, hips_seen) = pair(HIPS);
    // In a close-up the hips are below the picture, and the network guesses something inside of it
    let expected = face.map_or(across * 1.36, |(_, face)| (across * 1.36).max(face * 1.6));
    let long = length(minus(hips, shoulders));
    let whole = hips_seen > SURE && (hips[1] < bottom - long * 0.12 || long > expected * 1.4);
    let hips = if whole { hips } else { [neck[0] + (neck[0] - face.map_or(neck[0], |f| f.0[0])) * 0.3, neck[1] + expected * 1.75] };
    let from = shoulders;
    let chest = between(from, hips, 0.21);
    let waist = between(from, hips, 0.61);
    let torso = length(minus(neck, waist)).max(1.0);

    // The line across the chest is tilted like the shoulders
    let line = minus(joints[SHOULDERS[0]].0, joints[SHOULDERS[1]].0);
    let spine = minus(neck, waist);
    let level = [-spine[1], spine[0]];
    let line = if dot(line, level) < 0.0 { line.map(|n| -n) } else { line };
    let tilt = dot([-level[1], level[0]], line).atan2(dot(level, line));
    let angle = level[1].atan2(level[0]) + tilt.clamp(-0.6, 0.6);

    // 1: upright, 0: lies
    let up = (hips[1] - neck[1]) / length(minus(hips, neck)).max(1.0);
    let upright = ((up - 0.5) / 0.35).clamp(0.0, 1.0);
    let (knees, knees_seen) = pair(KNEES);
    let (ankles, ankles_seen) = pair(ANKLES);
    // The legs go straight down, or out of the picture
    let down = |a: Point, b: Point| (b[1] - a[1]) / length(minus(b, a)).max(1.0);
    let straight = [0, 1].iter().all(|&i| down(joints[HIPS[i]].0, joints[KNEES[i]].0) > 0.75);
    let far = length(minus(knees, hips)) > torso * 0.45;
    let folded = ankles_seen > SURE && [0, 1].iter().any(|&i| down(joints[KNEES[i]].0, joints[ANKLES[i]].0) < 0.6);
    let stands = whole && upright > 0.9 && (knees_seen < SURE * 0.6 || straight && far && !folded);
    // Knees right at the edge of the picture have nothing below them that could bend
    let bends = stands && knees_seen > SURE && knees[1] > hips[1] && bottom - knees[1] > torso * 0.25;
    let feet = if stands && ankles_seen > SURE && ankles[1] > knees[1] {
        ankles
    } else if stands && knees_seen > SURE && knees[1] > hips[1] {
        // The legs go on to the lower edge of the picture
        let end = bottom.min(hips[1] + torso * 2.0);
        let aside = (knees[0] - hips[0]) * (end - hips[1]) / (knees[1] - hips[1]);
        [hips[0] + if bends { knees[0] - hips[0] } else { aside }, end]
    } else if stands {
        // They would be about here, but nothing below the picture is needed
        [hips[0] + (hips[0] - waist[0]) * 0.3, bottom.min(hips[1] + torso * 2.0)]
    } else {
        // What it sits, crouches or lies on is right below the hips
        between(waist, hips, 1.9)
    };
    // From behind the shoulders are the other way round
    let front = joints[SHOULDERS[0]].0[0] > joints[SHOULDERS[1]].0[0];
    let calm = (330.0 / (torso * scale)).min(1.0);
    let rests = if stands || !whole { 1.0 } else { 0.8 };
    Body {
        feet,
        knees: (bends && knees[1] < feet[1]).then_some(knees),
        hips: stands.then_some(hips),
        waist,
        chest,
        neck,
        width: (across * 0.54).max(torso * 0.2),
        angle,
        sway: calm * upright * rests,
        legs: if stands && front { calm } else { 0.0 },
        breathing: calm.powf(0.7) * rests,
        sure: seen > SURE && joints[NECK].1 > SURE && (whole || face.is_some()),
    }
}

/// Where the neck meets the head: between the chin and the back of the jaw.
fn head_of(marks: &[Mark], eyes: Point, body: &Body) -> Option<Point> {
    let (a, chin, b) = (marks.first()?.0, marks.get(2)?.0, marks.get(4)?.0);
    let head = between(chin, middle(a, b), 0.12);
    let torso = length(minus(body.neck, body.waist)).max(1.0);
    let way = minus(head, body.neck);
    let up = dot(way, minus(body.neck, body.waist)) / torso;
    // From some sides the chin is in front of the neck, and not between it and the eyes
    let face = minus(eyes, body.neck);
    let towards = dot(way, face) > length(way) * length(face) * 0.6;
    (up > torso * 0.06 && up > length(way) * 0.35 && towards).then_some(head)
}

/// Looks for the edges of both lids, starting from the points of the network. `outer` is the corner that is
/// away from the nose: 0 at the left, 1 at the right.
fn eye_of(sizes: &Sizes, marks: &[Mark], points: [usize; 6], outer: usize) -> Option<Eye> {
    let sure = points.iter().map(|&i| marks[i].1).sum::<f64>() / 6.0;
    let p = points.map(|i| marks[i].0);
    let (left, right) = (middle(p[0], p[3]), middle(p[2], p[5]));
    let width = length(minus(right, left));
    // One that is hidden by the hair or on the other side of the head
    if sure < 0.65 || width < 6.0 {
        return None;
    }
    // Everything below is counted in widths of the eye: u to the right, v down
    let x = minus(right, left).map(|n| n / width);
    let y = [-x[1], x[0]];
    let place = |u: f64, v: f64| [0, 1].map(|i| left[i] + (x[i] * u + y[i] * v) * width);
    let inside = |q: Point| [dot(minus(q, left), x) / width, dot(minus(q, left), y) / width];
    let step = ((width / 40.0).log2().floor().max(0.0) as usize).min(sizes.0.len() - 1);
    let picture = &sizes.0[step];
    let part = f64::from(picture.width()) / f64::from(sizes.0[0].width());
    let light = |u: f64, v: f64| {
        let [r, g, b] = smooth(picture, place(u, v).map(|n| n * part - 0.5));
        f64::from(0.3 * r + 0.6 * g + 0.1 * b)
    };
    const STEP: f64 = 0.02;
    // Lashes are much darker than the skin below the eye
    let mut cheek: Vec<f64> = (0..20).map(|i| light(0.2 + 0.03 * f64::from(i), 0.45)).collect();
    cheek.sort_by(f64::total_cmp);
    let limit = (cheek[10] * 0.42).min(95.0);
    // The dark run of a column that is nearest to "near": its upper and its lower end
    let run = |u: f64, near: f64| -> Option<[f64; 2]> {
        let dark: Vec<bool> = (0..90).map(|i| light(u, -1.2 + STEP * f64::from(i)) < limit).collect();
        let mut best: Option<[f64; 2]> = None;
        let mut i = 0;
        while i < dark.len() {
            let start = i;
            while i < dark.len() && dark[i] {
                i += 1;
            }
            if i > start + 1 {
                let found = [-1.2 + STEP * start as f64, -1.2 + STEP * i as f64];
                let away = |r: [f64; 2]| (r[0] - near).max(near - r[1]).max(0.0);
                if away(found) < 0.14 && best.is_none_or(|b| away(found) < away(b)) {
                    best = Some(found);
                }
            }
            i += 1;
        }
        best
    };
    let upper = inside(p[1]);
    let start = run(upper[0], upper[1] - 0.05);
    let mut lashes: Vec<[f64; 3]> = Vec::new();
    if let Some([top, end]) = start {
        lashes.push([upper[0], top, end]);
        for side in [-1.0, 1.0] {
            let (mut u, mut last) = (upper[0], [top, end]);
            loop {
                u += side * 0.03;
                if !(-0.55..=1.5).contains(&u) {
                    break;
                }
                let Some(next) = run(u, (last[0] + last[1]) / 2.0) else { break };
                // A strand of hair that touches the lashes is no part of them
                let top = next[0].max(last[0] - 0.05);
                let end = next[1].min(last[1] + 0.06);
                if end - top < STEP {
                    break;
                }
                last = [top, end];
                lashes.push([u, top, end]);
            }
        }
    }
    lashes.sort_by(|a, b| a[0].total_cmp(&b[0]));
    // The edge of the lower lid: from the cheek upwards, the first thing that is not skin
    let look = |u: f64, v: f64| -> [f64; 3] {
        let [r, g, b] = smooth(picture, place(u, v).map(|n| n * part - 0.5)).map(f64::from);
        let light = 0.3 * r + 0.59 * g + 0.11 * b;
        [(light + 12.0).ln() * 0.5, (r - light) / (light + 12.0), (b - light) / (light + 12.0)]
    };
    let usual_look = |spots: &mut dyn Iterator<Item = (f64, f64)>| -> [f64; 3] {
        let all: Vec<[f64; 3]> = spots.map(|(u, v)| look(u, v)).collect();
        [0, 1, 2].map(|i| {
            let mut row: Vec<f64> = all.iter().map(|c| c[i]).collect();
            row.sort_by(f64::total_cmp);
            row[row.len() / 2]
        })
    };
    let differs = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|i| (a[i] - b[i]).powi(2)).iter().sum::<f64>().sqrt();
    let under = [3, 4, 5].map(|i| inside(p[i]));
    // Where the network has the lower lid. Beyond its ends it goes on like the line between them
    let guessed = |u: f64| {
        let [l, m, r] = under;
        let n = ((u - l[0]) / (r[0] - l[0])).clamp(-0.5, 1.5);
        let deep = m[1] - (l[1] + r[1]) / 2.0;
        l[1] + (r[1] - l[1]) * n + deep * (1.0 - (2.0 * n - 1.0).powi(2)).max(-0.5)
    };
    let grid = |from: f64, to: f64, n: usize| (0..=n).map(move |i| from + (to - from) * i as f64 / n as f64);
    let skin = usual_look(&mut grid(0.2, 0.8, 12).flat_map(|u| grid(0.2, 0.35, 5).map(move |d| (u, d))).map(|(u, d)| (u, guessed(u) + d)));
    let mut lower_edge: Vec<[f64; 2]> = Vec::new();
    for u in grid(-0.4, 1.4, 90) {
        let from = guessed(u);
        let near = usual_look(&mut grid(0.16, 0.34, 9).map(|d| (u, from + d)));
        // Hair hangs there
        if differs(near, skin) > 0.2 {
            continue;
        }
        let other: Vec<bool> = grid(0.2, -0.4, 60).map(|d| differs(look(u, from + d), near) > 0.13).collect();
        if let Some(i) = (0..other.len() - 7).find(|&i| other[i] && other[i..i + 7].iter().filter(|o| **o).count() >= 6) {
            lower_edge.push([u, from + 0.2 - 0.01 * i as f64]);
        }
    }

    // The effect draws both lids as arches from corner to corner, so all of it is fitted at once: the
    // corners and how high and how deep the lids are, for every place their highest points may have.
    // Single lashes that stick out count less
    let arch = |u: f64, [from, to]: [f64; 2], top: f64| {
        let n = (u - from) / (to - from);
        let away = (n - top) / if n < top { top } else { 1.0 - top };
        (1.0 - away * away).max(0.0)
    };
    let upper_edge: Vec<[f64; 2]> = lashes.iter().map(|l| [l[0], l[1]]).filter(|q| (-0.45..0.05).contains(&(q[1] - upper[1]))).collect();
    let far = |usual: f64, range: [f64; 2]| {
        let found = if usual < 0.5 { lashes.first() } else { lashes.last() };
        found.map_or(usual, |l| l[0]).clamp(range[0], range[1])
    };
    let ends = [far(-0.2, [-0.36, -0.1]), far(1.2, [1.06, 1.34])];
    let mut best = (f64::MAX, [0.0; 4], ends, [0.5; 2]);
    for (da, db) in (-2..=2).flat_map(|i| (-2..=2).map(move |k| (0.04 * f64::from(i), 0.04 * f64::from(k)))) {
        let ends = [ends[0] + da, ends[1] + db];
        for (high, low) in (0..=6).flat_map(|i| (0..=6).map(move |k| (0.2 + 0.1 * f64::from(i), 0.2 + 0.1 * f64::from(k)))) {
            // What a point should be like: left corner, right corner, height above and depth below
            let row = |u: f64, above: bool| {
                let n = (u - ends[0]) / (ends[1] - ends[0]);
                let a = arch(u, ends, if above { high } else { low });
                [1.0 - n, n, if above { a } else { 0.0 }, if above { 0.0 } else { a }]
            };
            let within = |q: &&[f64; 2]| q[0] > ends[0] && q[0] < ends[1];
            let points: Vec<([f64; 4], f64, bool)> = upper_edge.iter().filter(within).map(|q| (row(q[0], true), q[1], true))
                .chain(lower_edge.iter().filter(within).map(|q| (row(q[0], false), q[1], false)))
                .collect();
            // What it is usually like, for the parts that hair covers. The thick end of the lashes is at the
            // outer corner
            let end = |i: usize| -> (f64, f64) {
                let near = lashes.iter().min_by(|a, b| (a[0] - ends[i]).abs().total_cmp(&(b[0] - ends[i]).abs()));
                let found = near.filter(|l| i == outer && (l[0] - ends[i]).abs() < 0.06);
                found.map_or((0.0, 1.5), |l| ((l[1] + (l[2] - l[1]) * 0.6).clamp(-0.2, 0.03), 25.0))
            };
            let known = [
                ([1.0, 0.0, 0.0, 0.0], end(0)),
                ([0.0, 1.0, 0.0, 0.0], end(1)),
                (row(upper[0], true), (upper[1] - 0.2, 1.5)),
                (row(under[1][0], false), (under[1][1] - 0.02, 1.5)),
            ];
            let mut found = [0.0, 0.0, upper[1] - 0.2, under[1][1]];
            for _ in 0..5 {
                let mut m = [[0.0; 5]; 4];
                let mut add = |row: [f64; 4], value: f64, weight: f64| {
                    for i in 0..4 {
                        for k in 0..4 {
                            m[i][k] += weight * row[i] * row[k];
                        }
                        m[i][4] += weight * row[i] * value;
                    }
                };
                for (row, value, above) in &points {
                    add(*row, *value, weight_of(value - (0..4).map(|i| row[i] * found[i]).sum::<f64>(), *above));
                }
                known.iter().for_each(|(row, (value, weight))| add(*row, *value, *weight));
                found = solve(m);
            }
            let error = |q: &([f64; 4], f64, bool)| {
                let away = q.1 - (0..4).map(|i| q.0[i] * found[i]).sum::<f64>();
                (away * away).min(0.01)
            };
            let missed = |q: &&[f64; 2]| !within(q);
            let outside = lower_edge.iter().filter(missed).filter(|q| upper_edge.iter().any(|t| (t[0] - q[0]).abs() < 0.02 && q[1] - t[1] > 0.07)).count();
            let error = points.iter().map(error).sum::<f64>() + 0.003 * outside as f64
                + known.iter().map(|(row, (value, weight))| 0.2 * weight * ((0..4).map(|i| row[i] * found[i]).sum::<f64>() - value).powi(2)).sum::<f64>();
            if error < best.0 {
                best = (error, found, ends, [high, low]);
            }
        }
    }
    let (_, [va, vb, above, below], [ua, ub], [high, low]) = best;
    let (a, b) = ([ua, va], [ub, vb]);
    let line = |u: f64| a[1] + (b[1] - a[1]) * (u - a[0]) / (b[0] - a[0]);
    // A little more, so that no lashes stay above the closed eye
    let above = above.min(-0.08) - 0.02;
    let below = below.max(0.05);
    let at = |top: f64, height: f64| {
        let u = a[0] + (b[0] - a[0]) * top;
        place(u, line(u) + height)
    };
    Some(Eye { corners: [place(a[0], a[1]), place(b[0], b[1])], top: at(high, above), bottom: at(low, below), lashes: None })
}

/// How much a point counts that is this far below its lid. Lashes stick out to one side only.
fn weight_of(away: f64, above: bool) -> f64 {
    let lash = if above { -away } else { away };
    let usual = if lash > 0.0 { 0.02 } else { 0.05 };
    1.0 / (1.0 + (away / usual).powi(2))
}

/// Four equations with four unknown numbers, each with its result at the end.
fn solve(mut m: [[f64; 5]; 4]) -> [f64; 4] {
    for i in 0..4 {
        let best = (i..4).max_by(|&a, &b| m[a][i].abs().total_cmp(&m[b][i].abs())).unwrap_or(i);
        m.swap(i, best);
        let row = m[i].map(|n| n / if m[i][i].abs() < 1e-12 { 1.0 } else { m[i][i] });
        m[i] = row;
        for (k, other) in m.iter_mut().enumerate() {
            if k != i {
                let times = other[i];
                other.iter_mut().zip(row).for_each(|(n, r)| *n -= times * r);
            }
        }
    }
    m.map(|row| row[4])
}

/// The colors of one thing, as how light they are and which tint they have. The tint is compared to the
/// light, so shadows on red hair are still the same red, and black glasses are not.
struct Colors {
    middle: [f64; 3],
    /// Inverse of the covariance.
    spread: [[f64; 3]; 3],
}

impl Colors {
    fn tint([r, g, b]: [f32; 3]) -> [f64; 3] {
        let [r, g, b] = [r, g, b].map(f64::from);
        let light = 0.3 * r + 0.59 * g + 0.11 * b;
        // Light in small steps: strands may be much darker or lighter than the others
        [(light + 20.0).ln() * 0.25, (b - light) / (light + 12.0), (r - light) / (light + 12.0)]
    }
    /// `None` if there are too few. Leaves out what does not belong to the rest.
    fn of(all: &[[f32; 3]]) -> Option<Self> {
        let all: Vec<[f64; 3]> = all.iter().map(|c| Self::tint(*c)).collect();
        if all.len() < 60 {
            return None;
        }
        let middle = [0, 1, 2].map(|i| {
            let mut row: Vec<f64> = all.iter().map(|c| c[i]).collect();
            row.sort_by(f64::total_cmp);
            row[row.len() / 2]
        });
        let mut found = Self { middle, spread: [[300.0, 0.0, 0.0], [0.0, 300.0, 0.0], [0.0, 0.0, 300.0]] };
        for _ in 0..4 {
            let used: Vec<_> = all.iter().filter(|c| found.away(**c) < 7.0).collect();
            if used.len() < 30 {
                break;
            }
            let n = used.len() as f64;
            let middle = [0, 1, 2].map(|i| used.iter().map(|c| c[i]).sum::<f64>() / n);
            let mut m = [[0.0; 3]; 3];
            for (i, row) in m.iter_mut().enumerate() {
                for (k, cell) in row.iter_mut().enumerate() {
                    *cell = used.iter().map(|c| (c[i] - middle[i]) * (c[k] - middle[k])).sum::<f64>() / n;
                }
                // Pictures are never this even
                row[i] += [0.006, 0.0012, 0.0012][i];
            }
            found = Self { middle, spread: inverse(m) };
        }
        Some(found)
    }
    /// How different a color is, squared, 1 is the usual difference.
    fn away(&self, c: [f64; 3]) -> f64 {
        let d = [0, 1, 2].map(|i| c[i] - self.middle[i]);
        (0..3).map(|i| (0..3).map(|k| d[i] * self.spread[i][k] * d[k]).sum::<f64>()).sum()
    }
}

fn inverse(m: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let part = |i: usize, k: usize| {
        let [a, b, c, d] = [(i + 1) % 3, (i + 2) % 3, (k + 1) % 3, (k + 2) % 3];
        m[a][c] * m[b][d] - m[a][d] * m[b][c]
    };
    let whole = (0..3).map(|k| m[0][k] * part(0, k)).sum::<f64>();
    [0, 1, 2].map(|i| [0, 1, 2].map(|k| part(k, i) / whole))
}

/// What was taken for hair but lies on it: glasses, a headband, the fingernails of a hand at the head. They may
/// have the colors of gray hair, and hair can be seen through glasses. But they start somewhere darker than all
/// the hair and end at a clear edge, or a frame or a finger is around them.
fn things_on(found: &GrayImage, small: &RgbaImage, size: f64, is_face: impl Fn(u32, u32) -> bool) -> GrayImage {
    let odd = |n: f64| (n as u32).max(1) * 2 + 1;
    let (w, h) = found.dimensions();
    let white = |is: bool| Luma([if is { 255 } else { 0 }]);
    let solid = |x: u32, y: u32| small.get_pixel(x, y).0[3] > 60;
    let light = |x: u32, y: u32| {
        let [r, g, b, _] = small.get_pixel(x, y).0.map(u32::from);
        (3 * r + 6 * g + b) / 10
    };
    let usual = |part: &GrayImage| {
        let mut all: Vec<u32> = part.enumerate_pixels().filter(|p| p.2.0[0] > 0).map(|(x, y, _)| light(x, y)).collect();
        all.sort_unstable();
        all.get(all.len() / 2).copied().unwrap_or(255)
    };
    let hair = usual(found);
    let unit = size * size / 4.0;
    // Where it surely is one or the other
    let dark = GrayImage::from_fn(w, h, |x, y| {
        let (n, is_found) = (light(x, y) * 100, found.get_pixel(x, y).0[0] > 0);
        white(solid(x, y) && !is_face(x, y) && n < hair * if is_found { 36 } else { 75 })
    });
    let wide = odd(size / 110.0);
    let dark = mask::keep_parts(&mask::shrink(&dark, wide), |area, _| area as f64 > unit * 0.004);
    let bright = GrayImage::from_fn(w, h, |x, y| white(found.get_pixel(x, y).0[0] > 0 && light(x, y) * 100 > hair * 80));
    let bright = mask::shrink(&bright, 3);
    let most = mask::parts(&bright).iter().map(Vec::len).max().unwrap_or(0);
    let sure = mask::keep_parts(&bright, |area, _| area * 20 > most);
    // Both spread over everything that is even, and meet at the clearest edges
    let change = |i: usize, k: usize| {
        let all = small.as_raw();
        (0..3).map(|n| all[i * 4 + n].abs_diff(all[k * 4 + n])).max().unwrap_or(0)
    };
    let mut kind: Vec<u8> = dark.iter().zip(sure.iter()).map(|(d, s)| if *d > 0 { 2 } else { u8::from(*s > 0) }).collect();
    let mut open = vec![Vec::new(); 256];
    (0..kind.len()).filter(|&i| kind[i] > 0).for_each(|i| open[0].push((i, kind[i])));
    let mut level = 0;
    while level < 256 {
        let Some((i, now)) = open[level].pop() else {
            level += 1;
            continue;
        };
        if kind[i] == 0 {
            kind[i] = now;
        } else if kind[i] != now {
            continue;
        }
        let (x, y) = (i as u32 % w, i as u32 / w);
        let near = [(x > 0, -1, 0), (x + 1 < w, 1, 0), (y > 0, 0, -1), (y + 1 < h, 0, 1)];
        for (_, a, b) in near.into_iter().filter(|n| n.0) {
            let (x, y) = (x.wrapping_add_signed(a), y.wrapping_add_signed(b));
            let k = (y * w + x) as usize;
            if kind[k] == 0 && solid(x, y) && !is_face(x, y) {
                open[level.max(change(i, k) as usize)].push((k, now));
            }
        }
    }
    let mut things = GrayImage::from_fn(w, h, |x, y| white(kind[(y * w + x) as usize] == 2));

    // Small pieces that something else than hair is around
    let rest = mask::shrink(&mask::both(found, &mask::invert(&things)), 3);
    let parts = mask::parts(&rest);
    let Some(main) = parts.iter().max_by_key(|p| p.len()) else { return things };
    let paint = |part: &[usize]| {
        let mut one = GrayImage::new(w, h);
        part.iter().for_each(|&i| one.as_mut()[i] = 255);
        one
    };
    let main_part = paint(main);
    let body = GrayImage::from_fn(w, h, |x, y| white(solid(x, y)));
    for part in parts.iter().filter(|p| p.len() >= 12 && p.len() < main.len()) {
        let above = part.iter().filter(|&&i| !is_face(i as u32 % w, i as u32 / w)).count();
        if above * 2 < part.len() {
            continue;
        }
        let one = paint(part);
        let next = mask::both(&mask::grow(&one, odd(size / 40.0)), &mask::invert(&mask::grow(&one, 5)));
        let [all, inside, hair] = [&next, &mask::both(&next, &body), &mask::both(&next, &main_part)].map(|m| mask::white(m) as f64);
        // A single strand has nothing next to it
        if inside > all * 0.75 && hair < inside * 0.3 {
            things = mask::either(&things, &mask::grow(&one, 5));
        }
    }
    things
}

/// The hair, learned from the strands above the brows. `size` is the size of the face.
fn hair_of(picture: &RgbaImage, marks: &[Mark], eyes: &[Eye], joints: &[Mark], face: Point, size: f64) -> Option<GrayImage> {
    let (w, h) = (picture.width().div_ceil(2), picture.height().div_ceil(2));
    let small = imageops::resize(picture, w, h, imageops::FilterType::Triangle);
    let color = |p: Point| -> Option<[f32; 3]> {
        let (x, y) = (p[0] / 2.0, p[1] / 2.0);
        let inside = x >= 0.0 && y >= 0.0;
        let pixel = inside.then(|| small.get_pixel_checked(x as u32, y as u32)).flatten()?;
        (pixel.0[3] > 200).then(|| [0, 1, 2].map(|i| f32::from(pixel.0[i])))
    };
    let center = |points: &[usize]| {
        let sum = points.iter().fold([0.0; 2], |s, &i| [s[0] + marks[i].0[0], s[1] + marks[i].0[1]]);
        sum.map(|n| n / points.len() as f64)
    };
    let (brows, chin) = (center(&BROWS), marks[2].0);
    let down = minus(chin, brows);
    let down = if length(down) > size * 0.2 { down.map(|n| n / length(down)) } else { [0.0, 1.0] };
    let across = [down[1], -down[0]];
    let spots = |from: Point, wide: f64, start: f64, end: f64| {
        (0..60).flat_map(move |i| (0..60).map(move |k| (i, k))).map(move |(i, k)| {
            let (a, b) = ((f64::from(i) / 59.0 - 0.5) * wide * size, (start + (end - start) * f64::from(k) / 59.0) * size);
            [0, 1].map(|n| from[n] + across[n] * a + down[n] * b)
        })
    };
    // Skin: nose and cheeks, and the shoulders
    let nose = marks[23].0;
    let mut other: Vec<[f32; 3]> = spots(nose, 0.35, -0.08, 0.1).filter_map(color).collect();
    let body = [joints[SHOULDERS[0]], joints[SHOULDERS[1]]];
    if body.iter().all(|j| j.1 > SURE) {
        let line = (0..400).map(|i| between(body[0].0, body[1].0, f64::from(i) / 399.0)).filter(|p| length(minus(*p, joints[NECK].0)) > size * 0.45);
        other.extend(line.filter_map(color));
    }
    let skin = Colors::of(&other);
    // What is next to the hair and may have a color like it: the shadow under the chin, and clothes
    let around = |p: Point, wide: f64| -> Vec<[f32; 3]> {
        let part = |n: i32| f64::from(n) / 29.0 - 0.5;
        (0..900).filter_map(|i| color([p[0] + part(i % 30) * wide * size, p[1] + part(i / 30) * wide * size])).collect()
    };
    let mut others = vec![spots(chin, 0.3, 0.04, 0.22).filter_map(color).collect()];
    for side in SHOULDERS.map(|s| joints[s]).into_iter().filter(|j| j.1 > SURE) {
        others.push(around(side.0, 0.3));
        others.push(around(between(side.0, joints[NECK].0, 0.4), 0.3));
    }
    // Strands over the forehead. Skin between them does not count
    let strands: Vec<[f32; 3]> = spots(brows, 0.85, -0.42, -0.1)
        .filter_map(color)
        .filter(|c| skin.as_ref().is_none_or(|s| s.away(Colors::tint(*c)) > 9.0))
        .collect();
    let mut hair = Colors::of(&strands)?;
    // Hair may hang there too
    let others: Vec<Colors> = others.iter().filter_map(|c| Colors::of(c)).filter(|o| hair.away(o.middle) > 4.0).collect();
    // `sure`: how much closer it may be to them and still count
    let is_hair = |hair: &Colors, [x, y]: [u32; 2], limit: f64, sure: f64| {
        let c = Colors::tint([0, 1, 2].map(|i| f32::from(small.get_pixel(x, y).0[i])));
        let away = hair.away(c);
        let low = dot(minus([f64::from(x) * 2.0, f64::from(y) * 2.0], brows), down) > 0.0;
        let all = |others: &[Colors]| others.iter().all(|o| away < o.away(c) * sure);
        away < limit && skin.as_ref().is_none_or(|s| away < s.away(c)) && (!low || all(&others))
    };
    let select = |hair: &Colors, limit: f64| {
        GrayImage::from_fn(w, h, |x, y| {
            let p = small.get_pixel(x, y).0;
            let near = length(minus([f64::from(x) * 2.0, f64::from(y) * 2.0], face)) < size * 3.2;
            let is = near && p[3] > 60 && is_hair(hair, [x, y], limit, 2.5);
            Luma([if is { 255 } else { 0 }])
        })
    };
    // Learned again from what was found around the head: the strands in the shadow are darker
    for _ in 0..2 {
        let found = mask::shrink(&select(&hair, 11.0), 3);
        let around: Vec<[f32; 3]> = found
            .enumerate_pixels()
            .step_by(5)
            .filter(|(x, y, p)| p.0[0] > 0 && length(minus([f64::from(*x) * 2.0, f64::from(*y) * 2.0], between(brows, face, -0.6))) < size * 0.8)
            .map(|(x, y, _)| [0, 1, 2].map(|i| f32::from(small.get_pixel(x, y).0[i])))
            .collect();
        hair = Colors::of(&around).unwrap_or(hair);
    }
    let odd = |n: f64| (n as u32).max(1) * 2 + 1;
    let solid = GrayImage::from_fn(w, h, |x, y| Luma([if small.get_pixel(x, y).0[3] > 60 { 255 } else { 0 }]));
    // Single dots away. Other shades of the hair count right next to it
    let found = mask::grow(&mask::shrink(&select(&hair, 11.0), 3), 3);
    let next = mask::both(&select(&hair, 18.0), &mask::grow(&found, odd(size / 40.0)));
    let found = mask::either(&found, &next);
    // Bright spots and dark lines between the strands
    let line = odd(size / 160.0);
    let found = mask::shrink(&mask::grow(&found, line), line);
    let hole = (size * size / 4.0 * 0.004) as usize;
    let mut found = mask::invert(&mask::keep_parts(&mask::invert(&found), |area, _| area > hole));
    // Eyes and mouth have similar colors with red hair
    // Everything inside of a shape, or only what is as dark as lashes
    let clear = |found: &mut GrayImage, shape: &[Point], all: bool| {
        let (xs, ys) = (shape.iter().map(|p| p[0] / 2.0), shape.iter().map(|p| p[1] / 2.0));
        let range = |all: &mut dyn Iterator<Item = f64>, end: u32| {
            let (low, high) = all.fold((f64::MAX, f64::MIN), |(l, h), n| (l.min(n), h.max(n)));
            (low.max(0.0) as u32)..(high.max(0.0) as u32 + 1).min(end)
        };
        let (xs, ys) = (range(&mut xs.into_iter(), w), range(&mut ys.into_iter(), h));
        for (x, y) in ys.flat_map(|y| xs.clone().map(move |x| (x, y))) {
            let p = [f64::from(x) * 2.0, f64::from(y) * 2.0];
            let sides = (0..shape.len()).map(|i| {
                let (a, b) = (shape[i], shape[(i + 1) % shape.len()]);
                (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
            });
            let (mut plus, mut less) = (false, false);
            sides.for_each(|s| if s > 0.0 { plus = true } else { less = true });
            let light = || small.get_pixel(x, y).0[..3].iter().map(|n| u32::from(*n)).sum::<u32>() / 3;
            if !(plus && less) && (all || light() < 65) {
                found.put_pixel(x, y, Luma([0]));
            }
        }
    };
    let mouth = center(&MOUTH);
    let reach = MOUTH.iter().map(|&i| length(minus(marks[i].0, mouth))).fold(size * 0.08, f64::max) * 1.35;
    let around_mouth = |i: usize| {
        let turn = i as f64 / 12.0 * std::f64::consts::TAU;
        [mouth[0] + reach * turn.cos(), mouth[1] + reach * 0.85 * turn.sin()]
    };
    let bright = GrayImage::from_fn(w, h, |x, y| {
        let p = small.get_pixel(x, y).0;
        Luma([if p[..3].iter().map(|n| u32::from(*n)).sum::<u32>() / 3 > 70 { 255 } else { 0 }])
    });
    let in_front = in_front(&mask::both(&select(&hair, 7.0), &bright), eyes);
    let without_face = |found: &mut GrayImage| {
        for eye in eyes {
            let whole = minus(eye.bottom, eye.top);
            let bottom = [0, 1].map(|i| eye.bottom[i] + whole[i] * 0.2);
            clear(found, &[eye.corners[0], eye.top, eye.corners[1], bottom], true);
            clear(found, &eye.lids(1.15)[0], false);
        }
        clear(found, &std::array::from_fn::<Point, 12, _>(around_mouth), true);
        // Brows with skin above and below them. Under the hair they cannot be told apart
        for brow in [&BROWS[..3], &BROWS[3..]] {
            for i in 0..=120 {
                let part = f64::from(i) / 40.0 - 0.5;
                let k = (part.floor().max(0.0) as usize).min(1);
                let p = between(marks[brow[k]].0, marks[brow[k + 1]].0, part - k as f64);
                let at = |n: f64| [0, 1].map(|i| ((p[i] + down[i] * n * size) / 2.0).max(0.0) as u32);
                let is = |[x, y]: [u32; 2]| found.get_pixel_checked(x, y).is_some_and(|p| p.0[0] > 0);
                let high = (0..30).map(|n| f64::from(n) / 30.0 * 0.12 - 0.06);
                if is(at(-0.075)) || is(at(0.075)) {
                    continue;
                }
                for [x, y] in high.map(at).filter(|&p| is(p)).collect::<Vec<_>>() {
                    for (x, y) in [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)] {
                        if x < w && y < h {
                            found.put_pixel(x, y, Luma([0]));
                        }
                    }
                }
            }
        }
        *found = mask::either(found, &in_front);
    };
    without_face(&mut found);
    let found = mask::both(&found, &solid);

    let things = things_on(&found, &small, size, |x, y| dot(minus([f64::from(x) * 2.0, f64::from(y) * 2.0], brows), down) > 0.0);
    let found = mask::both(&found, &mask::invert(&things));

    // Only what is connected with the head, and large enough
    let room = (size * size / 4.0 * 0.012) as usize;
    let found = mask::keep_parts(&found, |area, _| area > room);
    let head = GrayImage::from_fn(w, h, |x, y| {
        let near = length(minus([f64::from(x) * 2.0, f64::from(y) * 2.0], between(brows, face, -0.6))) < size * 0.8;
        Luma([if near { found.get_pixel(x, y).0[0] } else { 0 }])
    });
    let gap = odd(size / 60.0);
    let linked = |found: &GrayImage, gap: u32| mask::both(found, &mask::spread(&mask::both(&head, found), &mask::grow(found, gap)));
    let found = linked(&found, gap);
    // Clothes of the same color that only a thin strand touches: something large below the head
    let thin = odd(size / 50.0);
    let thick = mask::shrink(&found, thin);
    let of_head = linked(&thick, 1);
    let other = GrayImage::from_fn(w, h, |x, y| {
        let below = dot(minus([f64::from(x) * 2.0, f64::from(y) * 2.0], face), down) > size * 0.8;
        Luma([if below && of_head.get_pixel(x, y).0[0] == 0 { thick.get_pixel(x, y).0[0] } else { 0 }])
    });
    let other = mask::grow(&mask::keep_parts(&other, |area, _| area > room * 2), thin + 4);
    let other = mask::either(&other, &things);
    let found = linked(&mask::both(&found, &mask::invert(&other)), gap);

    // Thin strands go on from there in more shades than the rest. In something wide it would run into
    // clothes and glasses. Tips are still thinner, but so are the lines around the body: only a short way
    let strands = |limit: f64, dark: u32| {
        let mut found = GrayImage::from_fn(w, h, |x, y| {
            let p = small.get_pixel(x, y).0;
            let light = p[..3].iter().map(|n| u32::from(*n)).sum::<u32>() / 3;
            let is = p[3] > 60 && light > dark && is_hair(&hair, [x, y], limit, 4.0);
            Luma([if is && other.get_pixel(x, y).0[0] == 0 { 255 } else { 0 }])
        });
        without_face(&mut found);
        found
    };
    let long = strands(60.0, 55);
    let wide = odd(size / 45.0);
    let wide = mask::grow(&mask::shrink(&long, wide), wide + 2);
    let long = mask::both(&mask::grow(&mask::shrink(&long, 3), 3), &mask::both(&long, &mask::invert(&wide)));
    // Fingers and glasses may cut a strand in two. A fingernail is smaller than what is left of it
    let far = mask::keep_parts(&mask::both(&strands(30.0, 55), &mask::invert(&wide)), |area, _| area > room / 5);
    // Above the brows are only glasses, hats and things like that
    let far = GrayImage::from_fn(w, h, |x, y| {
        let below = dot(minus([f64::from(x) * 2.0, f64::from(y) * 2.0], brows), down) > 0.0;
        Luma([if below { far.get_pixel(x, y).0[0] } else { 0 }])
    });
    let near = mask::both(&far, &mask::grow(&found, odd(size / 14.0)));
    let start = mask::either(&found, &near);
    let all = mask::either(&start, &long);
    let found = mask::both(&all, &mask::spread(&start, &mask::grow(&all, 5)));
    let tips = mask::both(&strands(40.0, 40), &mask::grow(&found, odd(size / 26.0)));
    let all = mask::either(&found, &tips);
    let mut found = mask::spread(&found, &all);
    // The dark line around a strand belongs to it
    let next = mask::grow(&found, 3);
    let line = GrayImage::from_fn(w, h, |x, y| {
        let p = small.get_pixel(x, y).0;
        let light = p[..3].iter().map(|n| u32::from(*n)).sum::<u32>() / 3;
        Luma([if next.get_pixel(x, y).0[0] > 0 && p[3] > 60 && light < 90 { 255 } else { 0 }])
    });
    found = mask::either(&found, &line);
    without_face(&mut found);
    (mask::white(&found) as f64 > size * size / 4.0 * 0.12).then_some(found)
}

/// The strands in front of the eyes, from everything with the color of the hair in half the size of the picture.
/// They are thin and come down from the hair further above. An iris, the white of an eye and light spots on the
/// lid may have the same color, but there is skin above them.
fn in_front(colored: &GrayImage, eyes: &[Eye]) -> GrayImage {
    let (w, h) = colored.dimensions();
    let [mut inside, mut above, mut higher] = [0; 3].map(|_| GrayImage::new(w, h));
    for eye in eyes {
        let wide = length(minus(eye.corners[1], eye.corners[0]));
        let up = minus(eye.top, eye.bottom).map(|n| n / length(minus(eye.top, eye.bottom)).max(1.0));
        let [lid, lower] = eye.lids(1.0);
        let shape = lid.iter().copied().chain(lower.into_iter().rev());
        mask::fill(&mut inside, &shape.map(|p| p.map(|n| n / 2.0)).collect::<Vec<_>>());
        // Between two distances from the upper lid
        let over = |from: f64, to: f64| {
            let line = |far: f64| lid.iter().map(move |p| [0, 1].map(|i| (p[i] + up[i] * wide * far) / 2.0));
            line(to).chain(line(from).rev()).collect::<Vec<_>>()
        };
        mask::fill(&mut above, &over(0.0, 0.4));
        mask::fill(&mut higher, &over(0.25, 0.4));
    }
    let thick = eyes.first().map_or(1, |e| (length(minus(e.corners[1], e.corners[0])) * 0.045) as u32).max(1) * 2 + 1;
    let thick = mask::grow(&mask::shrink(&mask::both(colored, &inside), thick), thick + 2);
    let thin = mask::both(colored, &mask::invert(&mask::both(&thick, &inside)));
    mask::both(&mask::spread(&mask::both(&thin, &higher), &mask::both(&thin, &mask::either(&inside, &above))), &inside)
}

/// How far the hair reaches from a point, without single strands.
fn reach(hair: &GrayImage, from: Point) -> f64 {
    let spots = hair.enumerate_pixels().step_by(7).filter(|(_, _, p)| p.0[0] > 128);
    let mut far: Vec<f64> = spots.map(|(x, y, _)| length(minus([f64::from(x) * 2.0, f64::from(y) * 2.0], from))).collect();
    far.sort_by(f64::total_cmp);
    far.get(far.len() * 98 / 100).copied().unwrap_or_default().round()
}

/// Where a character moves. `scale` is the size of the picture on the screen.
fn find(picture: &RgbaImage, models: &Models, scale: f64) -> Result<Found> {
    let around = filled(picture).ok_or_else(|| Problem::new("nothingFound", ""))?;
    let sizes = Sizes::new(picture);
    let face = find_face(&models.face, &sizes)?;
    let joints = find_body(&models.body, &sizes, around)?;
    let marks = match face {
        Some((at, size, _)) => find_marks(&models.eyes, &sizes, at, size)?,
        None => Vec::new(),
    };
    let body = body_of(&joints, around, face.map(|f| (f.0, f.1)), scale);

    let eyes: Vec<Eye> = if marks.is_empty() { Vec::new() } else { (0..2).filter_map(|i| eye_of(&sizes, &marks, EYES[i], i)).collect() };
    let hair = face.and_then(|(at, size, _)| hair_of(picture, &marks, &eyes, &joints, at, size));
    let size = (picture.width().div_ceil(2), picture.height().div_ceil(2));
    let motion_hair = face.zip(hair.as_ref()).map(|((at, size, _), hair)| {
        let top = if joints[HEAD].1 > SURE { joints[HEAD].0 } else { [at[0], at[1] - size * 0.8] };
        Hair { top, length: reach(hair, top).max(1.0), strength: 1.0, waves: 1.0, speed: 1.0 }
    });
    let mut unsure = Vec::new();
    if !body.sure {
        unsure.push(Unsure::Body);
    }
    if eyes.len() < 2 {
        unsure.push(Unsure::Eyes);
    }
    if hair.is_none() {
        unsure.push(Unsure::Hair);
    }
    let part = |strength: f64| Part { strength: (strength * 20.0).round() / 20.0, speed: 1.0 };
    let motion = Motion {
        on: true,
        feet: body.feet,
        knees: body.knees,
        hips: body.hips,
        waist: body.waist,
        chest: body.chest,
        width: body.width,
        angle: Some(body.angle),
        neck: body.neck,
        head: face.and_then(|(at, ..)| head_of(&marks, at, &body)),
        sway: part(body.sway),
        legs: part(body.legs),
        breathing: part(body.breathing),
        steady: false,
        hair: motion_hair,
        eyes,
        blink: Blink { speed: 1.0, pause: 1.0, lash: 0.38 },
        cut: None,
    };
    Ok(Found { motion, hair: hair.unwrap_or_else(|| GrayImage::new(size.0, size.1)), unsure })
}

/// What `find_all` did with a character.
#[derive(Serialize)]
pub struct SetUp {
    pub key: String,
    pub unsure: Vec<Unsure>,
}

impl Project {
    /// Where a version moves. Nothing in the wallpaper changes.
    pub fn find_motion(&self, v: &Version, models: &Models) -> Result<Found> {
        find(&v.uncovered()?, models, self.place_of(v)?.scale)
    }

    /// Makes every version move that was never set up. One of a pose that was set up already follows
    /// that one. `progress` gets the finished part, 0 to 1.
    pub fn find_all(&self, models: &Models, progress: impl Fn(f64)) -> Result<Vec<SetUp>> {
        let all: Vec<Version> = self.versions()?.into_iter().filter(|v| !v.was_set_up()).collect();
        // First everything is found: until then the poses are as the user left them
        let mut found = Vec::new();
        for (i, v) in all.iter().enumerate() {
            found.push(match self.pose_motion(v)? {
                Some((motion, hair)) => Found { motion: Motion { on: true, ..motion }, hair, unsure: Vec::new() },
                None => self.find_motion(v, models)?,
            });
            progress((i + 1) as f64 / all.len() as f64 / 2.0);
        }
        let mut done = Vec::new();
        for (i, (v, found)) in all.iter().zip(found).enumerate() {
            self.save_motion(&v.key, found.motion, &found.hair)?;
            done.push(SetUp { key: v.key.clone(), unsure: found.unsure });
            progress(0.5 + (i + 1) as f64 / all.len() as f64 / 2.0);
        }
        Ok(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Standing from the front: only what is needed.
    fn joints() -> Vec<Mark> {
        let mut all = vec![([500.0, 100.0], 0.0); 26];
        let mut set = |i: usize, x: f64, y: f64| all[i] = ([x, y], 0.9);
        set(NOSE, 500.0, 120.0);
        set(NECK, 500.0, 220.0);
        for (side, x) in [(0, 60.0), (1, -60.0)] {
            set(SHOULDERS[side], 500.0 + 1.5 * x, 260.0);
            set(HIPS[side], 500.0 + x, 560.0);
            set(KNEES[side], 500.0 + x, 800.0);
            set(ANKLES[side], 500.0 + x, 1040.0);
        }
        all
    }
    fn body(joints: &[Mark], bottom: f64) -> Body {
        body_of(joints, [0.0, 0.0, 1000.0, bottom], Some(([500.0, 110.0], 130.0)), 1.0)
    }

    #[test]
    fn the_strength_fits_the_pose() {
        let stands = body(&joints(), 1080.0);
        assert!(stands.sure && stands.legs > 0.9 && stands.sway > 0.9);
        assert_eq!((stands.feet, stands.knees, stands.hips), ([500.0, 1040.0], Some([500.0, 800.0]), Some([500.0, 560.0])));
        // Cut off right below the knees, which are further to the right than the hips
        let mut cut = joints();
        for side in 0..2 {
            cut[KNEES[side]].0[0] += 24.0;
            cut[ANKLES[side]].1 = 0.1;
        }
        let cut = body(&cut, 820.0);
        assert!(cut.knees.is_none() && cut.feet[1] == 820.0 && (cut.feet[0] - 526.0).abs() < 1e-9);

        assert!(stands.angle.abs() < 1e-9);

        // One shoulder is lower, or it is seen from behind: the line goes along
        let mut leans = joints();
        leans[SHOULDERS[0]].0[1] += 36.0;
        assert!((body(&leans, 1080.0).angle - 0.2_f64.atan()).abs() < 1e-9);
        leans.swap(SHOULDERS[0], SHOULDERS[1]);
        assert!((body(&leans, 1080.0).angle - 0.2_f64.atan()).abs() < 1e-9);

        // The lower legs to the side: it sits, so the legs rest and the seat stays in place
        let mut sits = joints();
        for (side, x) in [(0, 700.0), (1, 800.0)] {
            sits[KNEES[side]].0 = [x - 200.0, 750.0];
            sits[ANKLES[side]].0 = [x + 100.0, 770.0];
        }
        let sits = body(&sits, 800.0);
        assert!(sits.legs == 0.0 && sits.sway > 0.5 && sits.feet[1] < 750.0 && sits.knees.is_none());

        // A close-up: the hips are somewhere below the picture
        let mut close = joints();
        for side in 0..2 {
            close[HIPS[side]] = ([500.0, 300.0], 0.2);
        }
        let close = body_of(&close, [0.0, 0.0, 1000.0, 300.0], Some(([500.0, 110.0], 130.0)), 4.0);
        assert!(close.legs == 0.0 && close.sway < 0.6 && close.waist[1] > 300.0);

        // Lies: the head would go up and down
        let lies: Vec<Mark> = joints().into_iter().map(|([x, y], sure)| ([y, x], sure)).collect();
        assert_eq!((body(&lies, 1000.0).sway, body(&lies, 1000.0).legs), (0.0, 0.0));
    }

    #[test]
    fn glasses_on_the_hair_are_not_hair() {
        // Gray hair with a dark glass in a brown frame. The hair behind it can be seen in its lower half
        let glass = |x: u32, y: u32| (80..160).contains(&x) && (40..90).contains(&y);
        let frame = |x: u32, y: u32| (76..164).contains(&x) && (36..94).contains(&y) && !glass(x, y);
        let strand = |x: u32| (x / 7 % 3) as u8 * 6;
        let picture = RgbaImage::from_fn(240, 200, |x, y| {
            image::Rgba(match () {
                _ if frame(x, y) => [120, 70, 20, 255],
                _ if glass(x, y) => [30 + (y - 40) as u8, 28 + (y - 40) as u8, 32 + (y - 40) as u8, 255],
                _ => [196 + strand(x), 190 + strand(x), 194 + strand(x), 255],
            })
        });
        let found = GrayImage::from_fn(240, 200, |x, y| Luma([if frame(x, y) || (glass(x, y) && y < 60) { 0 } else { 255 }]));
        let things = things_on(&found, &picture, 300.0, |_, y| y > 180);
        for (x, y, is) in [(120, 50, true), (120, 85, true), (85, 80, true), (40, 60, false), (120, 120, false), (200, 60, false), (120, 20, false)] {
            assert_eq!(things.get_pixel(x, y).0[0] > 0, is, "{x} {y}");
        }
    }

    #[test]
    fn an_eye_with_the_color_of_the_hair_is_not_hair() {
        let eye = Eye { corners: [[100.0, 200.0], [300.0, 200.0]], top: [200.0, 160.0], bottom: [200.0, 240.0], lashes: None };
        // In half the size: the eye between its lashes, with a pupil and lines that leave only thin parts of it
        let eyeball = |x: u32, y: u32| (60..140).contains(&x) && (88..112).contains(&y) && x % 6 != 0 && y % 6 != 0 || (60..140).contains(&x) && y == 90;
        // A light spot on the lid that touches it, and hair far above with skin below it
        let spot = |x: u32, y: u32| (96..104).contains(&x) && (74..90).contains(&y);
        let bangs = |_: u32, y: u32| y < 50;
        let strand = |x: u32, y: u32| (118..121).contains(&x) && y < 105;
        let found = |is: &dyn Fn(u32, u32) -> bool| in_front(&GrayImage::from_fn(200, 200, |x, y| Luma([if is(x, y) { 255 } else { 0 }])), &[eye.clone()]);
        assert_eq!(mask::white(&found(&|x, y| eyeball(x, y) || spot(x, y) || bangs(x, y))), 0);
        // A strand that hangs down from the hair stays
        let strands = found(&|x, y| strand(x, y) || spot(x, y) || bangs(x, y));
        assert!(strands.get_pixel(119, 100).0[0] > 0 && strands.get_pixel(100, 86).0[0] == 0);
    }

    #[test]
    fn hair_is_known_by_its_tint() {
        let strands: Vec<[f32; 3]> =
            (0..200).map(|i| 0.5 + (i % 20) as f32 / 40.0).map(|n| [150.0 * n, 50.0 * n, 65.0 * n]).collect();
        let hair = Colors::of(&strands).unwrap();
        let away = |c: [f32; 3]| hair.away(Colors::tint(c));
        // The same red in the light and in the shadow
        assert!(away([165.0, 55.0, 71.0]) < 11.0 && away([60.0, 20.0, 26.0]) < 11.0);
        // Skin, black glasses, a green shirt
        for other in [[235.0, 190.0, 170.0], [30.0, 26.0, 27.0], [40.0, 90.0, 80.0]] {
            assert!(away(other) > 18.0, "{other:?}");
        }
        assert!(Colors::of(&strands[..10]).is_none());
    }
}
