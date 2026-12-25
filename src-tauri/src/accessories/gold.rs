//! Glasses and bracelets of gold: finds the metal where something was painted roughly over it, and draws an
//! arm without its bracelets.

use std::ops::Range;

use image::{GrayImage, Luma, Rgba, RgbaImage};
use rayon::prelude::*;

use super::Point;
use crate::mask;

/// Hue in degrees, saturation and brightness.
fn hsv(p: &Rgba<u8>) -> [f32; 3] {
    let [r, g, b] = [p[0], p[1], p[2]].map(|n| f32::from(n) / 255.0);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let d = hi - lo;
    if d < 1e-4 {
        return [0.0, 0.0, hi];
    }
    let hue = if hi == r { (g - b) / d } else if hi == g { 2.0 + (b - r) / d } else { 4.0 + (r - g) / d };
    [(hue * 60.0).rem_euclid(360.0), d / hi, hi]
}

/// How saturated a color has to be to count as gold, by its hue. Skin is less yellow than gold, and pale.
#[derive(Clone, Copy, Debug)]
struct Limits {
    yellow: f32,
    tan: f32,
    brown: f32,
    red: f32,
}

impl Limits {
    fn of(self, hue: f32) -> f32 {
        match hue {
            36.0.. => self.yellow,
            30.0.. => self.tan,
            20.0.. => self.brown,
            _ => self.red,
        }
    }
    /// Surely gold.
    fn sure(self, p: &Rgba<u8>) -> bool {
        let [hue, s, v] = hsv(p);
        let yellow = (31.0..64.0).contains(&hue) && s > 0.45 && v > 0.2;
        let brown = (21.0..64.0).contains(&hue) && s > (self.brown + 0.12).max(0.42) && v > 0.3;
        p[3] > 128 && (yellow || brown)
    }
    /// Gold where it touches gold: its shadows. From 0 to 1.
    fn maybe(self, p: &Rgba<u8>) -> f32 {
        let [hue, s, v] = hsv(p);
        if p[3] < 40 || !(4.0..70.0).contains(&hue) {
            return 0.0;
        }
        ((s - self.of(hue)) / 0.08).clamp(0.0, 1.0) * ((v - 0.07) / 0.08).clamp(0.0, 1.0)
    }
}

/// So much around it shows what is not gold, in pixels.
const AROUND: i64 = 60;

/// What does not count as gold: the colors around what was painted.
fn limits(picture: &RgbaImage, group: &GrayImage, area: &Area) -> Limits {
    let bins = [30.0..36.0, 20.0..30.0, 4.0..20.0];
    let mut found: [Vec<f32>; 3] = Default::default();
    let mut found_in = 0;
    for (x, y) in area.spots().filter(|(x, y)| group.get_pixel(*x, *y)[0] == 0) {
        let p = picture.get_pixel(x, y);
        let [hue, s, v] = hsv(p);
        if p[3] > 250 && v > 0.45 && !(70.0..340.0).contains(&hue) {
            found_in += 1;
            if let Some(i) = bins.iter().position(|b| b.contains(&hue)) {
                found[i].push(s);
            }
        }
    }
    let allowed = found_in / 50;
    let mut limit = |i: usize, low: f32, high: f32| {
        found[i].sort_by(|a, b| b.total_cmp(a));
        found[i].get(allowed).map_or(low, |s| (s + 0.05).clamp(low, high))
    };
    Limits { yellow: 0.14, tan: limit(0, 0.24, 0.5), brown: limit(1, 0.3, 0.65), red: limit(2, 0.42, 0.75) }
}
/// Part of a picture.
#[derive(Clone, Debug)]
struct Area {
    x: Range<u32>,
    y: Range<u32>,
}

impl Area {
    /// Around the white part of a mask, with some room.
    fn around(m: &GrayImage, room: i64) -> Option<Self> {
        let [x0, y0, x1, y1] = mask::bounds(m)?;
        let range = |from: i64, to: i64, end: u32| (from - room).max(0) as u32..(to + room).min(end.into()) as u32;
        Some(Self { x: range(x0, x1, m.width()), y: range(y0, y1, m.height()) })
    }
    fn spots(&self) -> impl Iterator<Item = (u32, u32)> {
        self.y.clone().flat_map(|y| self.x.clone().map(move |x| (x, y)))
    }
    fn size(&self) -> [f32; 2] {
        [self.x.len() as f32, self.y.len() as f32]
    }
    fn middle(&self) -> [f32; 2] {
        [(self.x.start + self.x.end) as f32 / 2.0, (self.y.start + self.y.end) as f32 / 2.0]
    }
}

/// What was painted in one go: each one is something of its own, such as the bracelets of one arm.
fn groups(painted: &GrayImage) -> Vec<GrayImage> {
    let mut all = Vec::new();
    for part in mask::parts(&mask::above(&mask::grow(painted, 9), 127)) {
        let mut one = GrayImage::new(painted.width(), painted.height());
        for i in part {
            one.as_mut()[i] = if painted.as_raw()[i] > 127 { 255 } else { 0 };
        }
        all.push(one);
    }
    all
}

/// The gold where something was painted, from 0 to 255.
pub(super) fn find(picture: &RgbaImage, painted: &GrayImage) -> GrayImage {
    let mut found = GrayImage::new(picture.width(), picture.height());
    for group in groups(painted) {
        let Some(area) = Area::around(&group, AROUND) else { continue };
        let limits = limits(picture, &group, &area);
        let strength = |x, y| if group.get_pixel(x, y)[0] > 0 { limits.maybe(picture.get_pixel(x, y)) } else { 0.0 };
        let (mut sure, mut maybe) = (group.clone(), group.clone());
        for (x, y) in area.spots() {
            let on = strength(x, y) > 0.0;
            maybe.put_pixel(x, y, Luma([if on { 255 } else { 0 }]));
            sure.put_pixel(x, y, Luma([if on && limits.sure(picture.get_pixel(x, y)) { 255 } else { 0 }]));
        }
        // Single pixels happen everywhere
        let sure = mask::keep_parts(&sure, |size, _| size >= 6);
        let gold = mask::spread(&sure, &maybe);
        let mut own = GrayImage::new(picture.width(), picture.height());
        for (x, y) in area.spots().filter(|(x, y)| gold.get_pixel(*x, *y)[0] > 0) {
            own.put_pixel(x, y, Luma([(strength(x, y) * 255.0) as u8]));
        }
        shine(picture, &group, &area, &mut own);
        found = mask::either(&found, &own);
    }
    found
}

/// Adds what shines: small pale places that the gold surrounds.
fn shine(picture: &RgbaImage, group: &GrayImage, area: &Area, gold: &mut GrayImage) {
    let (w, h) = gold.dimensions();
    let pale = GrayImage::from_fn(w, h, |x, y| {
        if group.get_pixel(x, y)[0] == 0 || gold.get_pixel(x, y)[0] >= 128 {
            return Luma([0]);
        }
        let p = picture.get_pixel(x, y);
        let [hue, s, v] = hsv(p);
        Luma([if p[3] > 200 && v > 0.5 && (15.0..70.0).contains(&hue) && s > 0.05 { 255 } else { 0 }])
    });
    let most = (area.x.len() * area.y.len() / 900).clamp(40, 820);
    for part in mask::parts(&pale).into_iter().filter(|p| p.len() < most) {
        let (mut golden, mut other) = (0, 0);
        for i in &part {
            let (x, y) = (*i as i64 % i64::from(w), *i as i64 / i64::from(w));
            for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                if nx < 0 || ny < 0 || nx >= w.into() || ny >= h.into() {
                    other += 1;
                } else if pale.get_pixel(nx as u32, ny as u32)[0] == 0 {
                    if gold.get_pixel(nx as u32, ny as u32)[0] >= 128 { golden += 1 } else { other += 1 }
                }
            }
        }
        if golden > other {
            part.into_iter().for_each(|i| gold.as_mut()[i] = 255);
        }
    }
}

/// Color times strength, and strength, from 0 to 255.
type Shade = [f32; 4];

/// Between four pixels, empty outside.
fn sample(im: &RgbaImage, [x, y]: [f32; 2]) -> Shade {
    let (left, top) = (x.floor(), y.floor());
    let mut sum = [0.0; 4];
    for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        let (px, py) = (left + dx, top + dy);
        if px < 0.0 || py < 0.0 || px >= im.width() as f32 || py >= im.height() as f32 {
            continue;
        }
        let part = (1.0 - (x - px).abs()) * (1.0 - (y - py).abs());
        let p = im.get_pixel(px as u32, py as u32);
        let a = f32::from(p[3]) / 255.0;
        for c in 0..3 {
            sum[c] += part * a * f32::from(p[c]);
        }
        sum[3] += part * f32::from(p[3]);
    }
    sum
}

/// The picture seen along an arm: `u` goes along it, `v` across.
#[derive(Clone, Copy)]
struct Arm {
    middle: [f32; 2],
    along: [f32; 2],
    half: f32,
}

impl Arm {
    fn new(area: &Area, angle: f32) -> Self {
        let [w, h] = area.size();
        let (y, x) = angle.to_radians().sin_cos();
        Self { middle: area.middle(), along: [x, y], half: w.hypot(h) / 2.0 + 30.0 }
    }
    fn lines(&self) -> usize {
        (2.0 * self.half) as usize
    }
    fn spot(&self, u: f32, v: f32) -> [f32; 2] {
        let ([cx, cy], [ax, ay], h) = (self.middle, self.along, self.half);
        [cx + (u - h) * ax - (v - h) * ay, cy + (u - h) * ay + (v - h) * ax]
    }
    fn place(&self, x: f32, y: f32) -> [f32; 2] {
        let ([cx, cy], [ax, ay], h) = (self.middle, self.along, self.half);
        let [dx, dy] = [x - cx, y - cy];
        [dx * ax + dy * ay + h, -dx * ay + dy * ax + h]
    }
}

/// From where to where the bracelets reach on a line along the arm.
type Reach = (f32, f32);

/// Lines next to each other that all have a bracelet, starting with the line `first`.
struct Band<'a> {
    picture: &'a RgbaImage,
    arm: Arm,
    first: usize,
    lines: Vec<Reach>,
    /// The colors just before and just after the bracelets. `None` outside of the picture.
    before: Vec<Option<Shade>>,
    after: Vec<Option<Shade>>,
}

/// What it costs to go on to the next line on one side only.
const SLANT: f32 = 7.0;

impl<'a> Band<'a> {
    fn new(picture: &'a RgbaImage, arm: Arm, first: usize, lines: Vec<Reach>) -> Self {
        let side = |after: bool| {
            let shade = |(v, (from, to)): (usize, &Reach)| {
                let mut sum = [0.0; 4];
                for k in 0..3 {
                    let u = if after { to + k as f32 } else { from - k as f32 };
                    let [x, y] = arm.spot(u, (first + v) as f32);
                    if x < 0.0 || y < 0.0 || x >= picture.width() as f32 - 1.0 || y >= picture.height() as f32 - 1.0 {
                        return None;
                    }
                    let p = sample(picture, [x, y]);
                    (0..4).for_each(|i| sum[i] += p[i] / 3.0);
                }
                Some(sum)
            };
            lines.iter().enumerate().map(shade).collect::<Vec<_>>()
        };
        let (before, after) = (side(false), side(true));
        Self { picture, arm, first, lines, before, after }
    }

    /// All of them in an area.
    fn all(picture: &'a RgbaImage, gold: &GrayImage, area: &Area, angle: f32, shadows: bool) -> Vec<Self> {
        let arm = Arm::new(area, angle);
        let mut runs = runs(gold, arm, outline(area));
        if shadows {
            with_shadows(picture, arm, outline(area), &mut runs);
        }
        let mut all = Vec::new();
        let mut first = 0;
        for part in runs.split(Option::is_none) {
            if !part.is_empty() {
                all.push(Self::new(picture, arm, first, part.iter().flatten().copied().collect()));
            }
            first += part.len() + 1;
        }
        all
    }

    /// Which line of one side goes on in which one of the other, and how much they differ.
    fn matched(&self) -> (f32, Vec<[f32; 2]>) {
        let n = self.lines.len();
        let reach = (n / 3).clamp(4, 90);
        let far = |a: &Option<Shade>, b: &Option<Shade>| match (a, b) {
            (Some(a), Some(b)) => {
                (0..4).map(|i| (a[i] - b[i]).abs() * if i == 3 { 0.8 } else { 0.33 }).sum::<f32>().min(150.0)
            }
            _ => 20.0,
        };
        let mut cost = vec![f32::MAX; n * n];
        let mut from = vec![[0usize; 2]; n * n];
        for i in 0..n {
            for j in i.saturating_sub(reach)..(i + reach + 1).min(n) {
                let mut best = if i == 0 || j == 0 { ((i + j) as f32 * SLANT * 0.5, [0, 0]) } else { (f32::MAX, [0, 0]) };
                for (step, more) in [([1, 1], 0.0), ([1, 0], SLANT), ([0, 1], SLANT)] {
                    if i >= step[0] && j >= step[1] {
                        let before = cost[(i - step[0]) * n + j - step[1]];
                        if before < f32::MAX && before + more < best.0 {
                            best = (before + more, step);
                        }
                    }
                }
                if best.0 < f32::MAX {
                    cost[i * n + j] = best.0 + far(&self.before[i], &self.after[j]);
                    from[i * n + j] = best.1;
                }
            }
        }
        let whole = |[i, j]: [usize; 2]| cost[i * n + j] + (2 * n - 2 - i - j) as f32 * SLANT * 0.5;
        let ends = (n.saturating_sub(reach + 1)..n).flat_map(|k| [[n - 1, k], [k, n - 1]]);
        let end = ends.min_by(|a, b| whole(*a).total_cmp(&whole(*b))).unwrap_or([0, 0]);
        let (mut at, mut path) = (end, vec![end.map(|n| n as f32)]);
        while from[at[0] * n + at[1]] != [0, 0] {
            let step = from[at[0] * n + at[1]];
            at = [at[0] - step[0], at[1] - step[1]];
            path.push(at.map(|n| n as f32));
        }
        path.reverse();
        (whole(end), path)
    }

    /// Everything goes on from one side to the other, so that the edges of the arm, its outline and its
    /// shadows meet.
    fn draw(&self, out: &mut RgbaImage) {
        let n = self.lines.len();
        let mut path = self.matched().1;
        // Beyond the ends they stay parallel
        let (start, end) = (path[0], path[path.len() - 1]);
        path.insert(0, start.map(|v| v - n as f32));
        path.push(end.map(|v| v + n as f32));
        // Without its small steps
        let soft: Vec<[f32; 2]> = (0..path.len())
            .map(|k| {
                if k < 3 || k + 3 >= path.len() {
                    return path[k];
                }
                [0, 1].map(|i| path[k - 2..=k + 2].iter().map(|p| p[i]).sum::<f32>() / 5.0)
            })
            .collect();
        let last = n as f32 - 1.0;
        let pick = |side: &[Option<Shade>], v: f32| -> Option<Shade> {
            let v = v.clamp(0.0, last);
            let (a, k) = (v as usize, v.fract());
            let (p, q) = (side[a]?, side[(a + 1).min(n - 1)]?);
            Some([0, 1, 2, 3].map(|i| p[i] * (1.0 - k) + q[i] * k))
        };
        let corners = self.lines.iter().enumerate().flat_map(|(v, r)| [r.0, r.1].map(|u| self.arm.spot(u, (self.first + v) as f32)));
        let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in corners {
            low = [0, 1].map(|i| low[i].min(p[i]));
            high = [0, 1].map(|i| high[i].max(p[i]));
        }
        let range = |i: usize, end: u32| low[i].floor().max(0.0) as u32..(high[i].ceil().max(0.0) as u32 + 1).min(end);
        for y in range(1, out.height()) {
            for x in range(0, out.width()) {
                let [u, v] = self.arm.place(x as f32, y as f32);
                let v = v - self.first as f32;
                if v < -0.5 || v > last + 0.5 {
                    continue;
                }
                let (from, to) = self.lines[v.round().clamp(0.0, last) as usize];
                if u <= from || u >= to {
                    continue;
                }
                let s = (u - from) / (to - from);
                // The pair of lines that goes through here
                let here = |p: &[f32; 2]| p[0] * (1.0 - s) + p[1] * s;
                let k = soft.partition_point(|p| here(p) <= v).clamp(1, soft.len() - 1);
                let (a, b) = (soft[k - 1], soft[k]);
                let part = ((v - here(&a)) / (here(&b) - here(&a)).max(1e-3)).clamp(0.0, 1.0);
                let line = [0, 1].map(|i| a[i] * (1.0 - part) + b[i] * part);
                let color = match (pick(&self.before, line[0]), pick(&self.after, line[1])) {
                    (Some(p), Some(q)) => {
                        // Something next to nothing: a clear edge instead of a long fade
                        let gap = (p[3] - q[3]).abs() / 255.0;
                        let s = ((s - 0.5) * (1.0 + 9.0 * gap) + 0.5).clamp(0.0, 1.0);
                        let s = s * s * (3.0 - 2.0 * s);
                        [0, 1, 2, 3].map(|i| p[i] * (1.0 - s) + q[i] * s)
                    }
                    (Some(p), None) | (None, Some(p)) => self.joined(p, u, v),
                    _ => continue,
                };
                let a = color[3];
                let value = |i: usize| if a < 1.0 { 0 } else { (color[i] * 255.0 / a).round().clamp(0.0, 255.0) as u8 };
                out.put_pixel(x, y, Rgba([value(0), value(1), value(2), a.round() as u8]));
            }
        }
    }

    /// Only one side is known: runs into what is above and below instead of ending with an edge.
    fn joined(&self, mut color: Shade, u: f32, v: f32) -> Shade {
        const FADE: f32 = 28.0;
        let n = self.lines.len() as f32;
        for (far, line) in [(v + 0.5, -3.0), (n - 0.5 - v, n + 2.0)] {
            let next = sample(self.picture, self.arm.spot(u, self.first as f32 + line));
            if far >= FADE || color[3] < 250.0 || next[3] < 250.0 {
                continue;
            }
            let k = 1.0 - far.max(0.0) / FADE;
            let k = k * k * (3.0 - 2.0 * k);
            color = [0, 1, 2, 3].map(|i| color[i] * (1.0 - k) + next[i] * k);
        }
        color
    }
}

/// How wide the outline of a bracelet is.
fn outline(area: &Area) -> f32 {
    (area.size()[0].max(area.size()[1]) / 20.0).clamp(4.0, 16.0)
}

/// From the first to the last bracelet on every line along the arm, with the outline around them.
fn runs(gold: &GrayImage, arm: Arm, around: f32) -> Vec<Option<Reach>> {
    let n = arm.lines();
    let r = around.round() as i64;
    let mut on = GrayImage::new(n as u32, n as u32);
    for v in 0..n {
        for u in 0..n {
            let [x, y] = arm.spot(u as f32, v as f32).map(f32::round);
            let there = x >= 0.0 && y >= 0.0 && x < gold.width() as f32 && y < gold.height() as f32;
            if there && gold.get_pixel(x as u32, y as u32)[0] > 60 {
                on.put_pixel(u as u32, v as u32, Luma([255]));
            }
        }
    }
    let row = |v: usize| &on.as_raw()[v * n..(v + 1) * n];
    let ends: Vec<Option<(i64, i64)>> = (0..n)
        .map(|v| Some((row(v).iter().position(|m| *m > 0)? as i64, row(v).iter().rposition(|m| *m > 0)? as i64)))
        .collect();
    // Around it like a circle, and never less than the lines next to it have
    let grown: Vec<Option<Reach>> = (0..n as i64)
        .map(|v| {
            (-r..=r)
                .filter_map(|d| {
                    let (from, to) = (*ends.get(usize::try_from(v + d).ok()?)?)?;
                    let wide = ((r * r + 1 - d * d) as f32).sqrt().floor();
                    Some((from as f32 - wide - 1.0, to as f32 + wide + 1.0))
                })
                .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        })
        .collect();
    (0..n)
        .map(|v| {
            grown[v]?;
            grown[v.saturating_sub(3)..(v + 4).min(n)].iter().flatten().copied().reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        })
        .collect()
}

/// The shadow of a bracelet on the skin goes too: on until it is as light as further away.
fn with_shadows(picture: &RgbaImage, arm: Arm, around: f32, runs: &mut [Option<Reach>]) {
    let n = runs.len();
    let most = (around * 3.5) as usize;
    let light = |u: f32, v: usize| {
        let p = sample(picture, arm.spot(u, v as f32));
        (p[3] >= 250.0).then_some(0.3 * p[0] + 0.55 * p[1] + 0.15 * p[2])
    };
    let wide = |after: bool| -> Vec<f32> {
        let found: Vec<f32> = (0..n)
            .map(|v| {
                let Some((from, to)) = runs[v] else { return 0.0 };
                let step = |k: usize| light(if after { to + k as f32 } else { from - k as f32 }, v);
                let Some(line) = (0..most).map(step).collect::<Option<Vec<f32>>>() else { return 0.0 };
                let mut far = line[most / 2..].to_vec();
                far.sort_by(f32::total_cmp);
                let plain = far[far.len() / 2];
                // Dark lines and other parts are no shadow
                if line[0] < plain * 0.6 { 0.0 } else { line.iter().position(|l| *l > plain * 0.97).unwrap_or(0) as f32 }
            })
            .collect();
        let near = |v: usize, r: usize| v.saturating_sub(r)..(v + r + 1).min(n);
        let usual: Vec<f32> = (0..n)
            .map(|v| {
                let mut near = found[near(v, 7)].to_vec();
                near.sort_by(f32::total_cmp);
                near[near.len() * 3 / 5]
            })
            .collect();
        (0..n).map(|v| usual[near(v, 4)].iter().sum::<f32>() / near(v, 4).len() as f32).collect()
    };
    let (before, after) = (wide(false), wide(true));
    for (v, run) in runs.iter_mut().enumerate() {
        if let Some((from, to)) = run {
            *from -= before[v];
            *to += after[v];
        }
    }
}

/// The direction of the arm in degrees: where both sides of the bracelets fit together best.
fn direction(picture: &RgbaImage, gold: &GrayImage, area: &Area) -> f32 {
    let [w, h] = area.size();
    let score = |angle: f32| {
        let bands = Band::all(picture, gold, area, angle, false);
        let lines: usize = bands.iter().map(|b| b.lines.len()).sum();
        let wide: f32 = bands.iter().flat_map(|b| &b.lines).map(|(from, to)| to - from).sum();
        let unlike: f32 = bands.iter().map(|b| b.matched().0).sum();
        // An arm goes on there, not the air beside it
        let empty = |s: &Option<Shade>| s.map_or(0.5, |s| 1.0 - s[3] / 255.0);
        let air: f32 = bands.iter().flat_map(|b| b.before.iter().chain(&b.after)).map(empty).sum();
        (unlike + 50.0 * air + 30.0 * wide / w.hypot(h)) / lines.max(1) as f32
    };
    let scores: Vec<(f32, f32)> = (0..24).into_par_iter().map(|i| i as f32 * 7.5).map(|a| (a, score(a))).collect();
    scores.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0.0, |best| best.0)
}

/// Whether a line that shows the direction of an arm belongs to these bracelets.
fn crosses(area: &Area, [from, to]: &Way) -> bool {
    (0..=20).any(|i| {
        let [x, y] = [0, 1].map(|n| from[n] + (to[n] - from[n]) * f64::from(i) / 20.0);
        x >= area.x.start.into() && x <= area.x.end.into() && y >= area.y.start.into() && y <= area.y.end.into()
    })
}

/// A line along an arm.
pub(super) type Way = [Point; 2];

/// The picture without the bracelets that were found. `ways` are for arms whose direction is not found well.
pub(super) fn without(picture: &RgbaImage, gold: &GrayImage, painted: &GrayImage, ways: &[Way]) -> RgbaImage {
    let mut out = picture.clone();
    for group in groups(painted) {
        let own = mask::both(gold, &group);
        let Some(area) = Area::around(&mask::above(&own, 60), 0) else { continue };
        // The newest one counts
        let angle = match ways.iter().rev().find(|way| crosses(&area, way)) {
            Some([from, to]) => (to[1] - from[1]).atan2(to[0] - from[0]).to_degrees() as f32,
            None => direction(picture, &own, &area),
        };
        for band in Band::all(picture, &own, &area, angle, true) {
            band.draw(&mut out);
        }
    }
    out
}
