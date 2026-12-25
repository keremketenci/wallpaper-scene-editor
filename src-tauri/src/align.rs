//! Finds a part of one picture on another one of the same pose. When an AI draws a pose again, for
//! example with other clothes, nothing is on exactly the same spot anymore.

use std::sync::OnceLock;

use image::imageops::{self, FilterType};
use image::{GrayImage, Rgba, RgbaImage};

use crate::motion::Alignment;

type Point = [f64; 2];

/// A square is compared as this many points in each direction.
const POINTS: usize = 40;

/// Shades of gray, on a gray background. Each picture has half the size of the one before.
pub struct Shades([OnceLock<GrayImage>; 7]);

impl Shades {
    pub fn new(picture: &RgbaImage) -> Self {
        Self::on(picture, [110; 3])
    }
    /// On another background.
    pub fn on(picture: &RgbaImage, [r, g, b]: [u8; 3]) -> Self {
        let mut flat = RgbaImage::from_pixel(picture.width(), picture.height(), Rgba([r, g, b, 255]));
        imageops::overlay(&mut flat, picture, 0, 0);
        let shades = Self(Default::default());
        let _ = shades.0[0].set(imageops::grayscale(&flat));
        shades
    }

    fn level(&self, n: usize) -> &GrayImage {
        self.0[n].get_or_init(|| {
            let finer = self.level(n - 1);
            let [w, h] = [finer.width(), finer.height()].map(|n| n.div_ceil(2));
            imageops::resize(finer, w, h, FilterType::Triangle)
        })
    }

    /// With pixels that are about `size` times as large, and how large exactly.
    fn coarse(&self, size: f64) -> (&GrayImage, f64) {
        let level = self.level((size.log2().round().max(0.0) as usize).min(self.0.len() - 1));
        (level, f64::from(self.level(0).height()) / f64::from(level.height()))
    }
}

/// `None` if too much of the square is outside.
fn square((picture, size): (&GrayImage, f64), middle: Point, half: f64) -> Option<Vec<f32>> {
    let step = 2.0 * half / POINTS as f64;
    let mut outside = 0;
    let (w, h) = (i64::from(picture.width()), i64::from(picture.height()));
    let at = |x: i64, y: i64| f64::from(picture.get_pixel(x.clamp(0, w - 1) as u32, y.clamp(0, h - 1) as u32).0[0]);
    let mut all = Vec::with_capacity(POINTS * POINTS);
    for j in 0..POINTS {
        let y = (middle[1] - half + (j as f64 + 0.5) * step) / size - 0.5;
        for i in 0..POINTS {
            let x = (middle[0] - half + (i as f64 + 0.5) * step) / size - 0.5;
            if x < -1.0 || y < -1.0 || x > w as f64 || y > h as f64 {
                outside += 1;
            }
            let (left, top) = (x.floor(), y.floor());
            let (fx, fy, ix, iy) = (x - left, y - top, left as i64, top as i64);
            let row = |y: i64| at(ix, y) * (1.0 - fx) + at(ix + 1, y) * fx;
            all.push((row(iy) * (1.0 - fy) + row(iy + 1) * fy) as f32);
        }
    }
    (outside < POINTS * POINTS / 3).then_some(all)
}

/// From -1 to 1, 1 is the same picture. Brighter or darker does not matter.
fn likeness(a: &[f32], b: &[f32]) -> f32 {
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    let (ma, mb) = (mean(a), mean(b));
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        let (x, y) = (x - ma, y - mb);
        ab += x * y;
        aa += x * x;
        bb += y * y;
    }
    ab / (aa * bb).sqrt().max(1.0)
}

/// Where the square around `middle` of the old picture is on the new one, close to where `guess` puts
/// it: up to `reach` old pixels away and, if `sizes` is not 0, larger or smaller by that part.
/// `None` if nothing there looks like it.
pub fn find(old: &Shades, new: &Shades, guess: Alignment, middle: Point, half: f64, reach: f64, sizes: f64) -> Option<Alignment> {
    let around = |scale: f64, to: Point| Alignment {
        scale,
        offset: [0, 1].map(|i| to[i] - middle[i] * scale),
    };
    let start = guess.apply(middle);
    let mut best = (f32::MIN, guess.scale, start);
    let first = 2.0 * half / POINTS as f64;
    // From coarse to fine; every step looks at the neighbours of the best one so far
    for part in [1.0, 0.5, 0.25] {
        let size = (first * part).max(1.0);
        // A smaller square with finer points would forget what is around it, so the points stay as many
        // and only their picture gets sharper
        let (a, b) = (old.coarse(size), new.coarse(size * guess.scale));
        let wanted = square(a, middle, half)?;
        let step = first * part * guess.scale;
        let far = if part == 1.0 { (reach / first).ceil() as i32 } else { 2 };
        let size_step = 0.02 * part;
        let more = match (sizes > 0.0, part == 1.0) {
            (false, _) => 0,
            (true, true) => (sizes / size_step).round() as i32,
            (true, false) => 2,
        };
        let (_, scale, [x, y]) = best;
        best.0 = f32::MIN;
        for s in -more..=more {
            let scale = scale * (1.0 + f64::from(s) * size_step);
            for j in -far..=far {
                for i in -far..=far {
                    let to = [x + f64::from(i) * step, y + f64::from(j) * step];
                    let Some(there) = square(b, to, half * scale) else { continue };
                    // Along an edge every spot looks the same: then the closest one is right
                    let away = (to[0] - start[0]).hypot(to[1] - start[1]) / (reach * guess.scale);
                    let like = likeness(&wanted, &there) - (away * 0.02 + (scale / guess.scale - 1.0).abs() * 0.1) as f32;
                    if like > best.0 {
                        best = (like, scale, to);
                    }
                }
            }
        }
    }
    (best.0 > 0.55).then(|| around(best.1, best.2))
}

/// Looks again around a spot that `find` found, down to a part of a pixel. Also returns how alike they are.
pub fn refine(old: &Shades, new: &Shades, found: Alignment, middle: Point, half: f64) -> Option<(Alignment, f32)> {
    let (a, b) = (old.coarse(2.0 * half / POINTS as f64), new.coarse(2.0 * half / POINTS as f64 * found.scale));
    let wanted = square(a, middle, half)?;
    let like = |[x, y]: Point| square(b, [x, y], half * found.scale).map_or(f32::MIN, |there| likeness(&wanted, &there));
    let mut at = found.apply(middle);
    let mut best = like(at);
    let mut step = 1.0;
    while step > 0.1 {
        let around = [[-step, 0.0], [step, 0.0], [0.0, -step], [0.0, step]].map(|d| [at[0] + d[0], at[1] + d[1]]);
        let next = around.map(|p| (like(p), p)).into_iter().max_by(|x, y| x.0.total_cmp(&y.0))?;
        if next.0 > best { (best, at) = next } else { step /= 2.0 }
    }
    let offset = [0, 1].map(|i| at[i] - middle[i] * found.scale);
    Some((Alignment { scale: found.scale, offset }, best))
}

/// How different two whole pictures are if the first one is at `way` on the other one.
pub fn unlikeness(old: &Shades, new: &Shades, way: Alignment, size: Point) -> f64 {
    const STEP: f64 = 8.0;
    let (a, b) = (old.coarse(STEP), new.coarse(STEP * way.scale));
    let at = |(picture, size): (&GrayImage, f64), p: Point| {
        let [x, y] = p.map(|n| (n / size).floor());
        let inside = x >= 0.0 && y >= 0.0 && x < f64::from(picture.width()) && y < f64::from(picture.height());
        if inside { f64::from(picture.get_pixel(x as u32, y as u32).0[0]) } else { 110.0 }
    };
    let (mut sum, mut count) = (0.0, 0.0_f64);
    let mut y = STEP / 2.0;
    while y < size[1] {
        let mut x = STEP / 2.0;
        while x < size[0] {
            sum += (at(a, [x, y]) - at(b, way.apply([x, y]))).abs();
            count += 1.0;
            x += STEP;
        }
        y += STEP;
    }
    sum / count.max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Some shapes, drawn `scale` times as large and moved.
    fn picture(scale: f64, moved: Point, hat: bool) -> RgbaImage {
        RgbaImage::from_fn(600, 800, |x, y| {
            let [x, y] = [(f64::from(x) - moved[0]) / scale, (f64::from(y) - moved[1]) / scale];
            let round = |a: f64, b: f64, r: f64| (x - a).hypot(y - b) < r;
            let shade = if round(250.0, 300.0, 18.0) || round(340.0, 310.0, 14.0) {
                20
            } else if hat && (200.0..400.0).contains(&x) && (190.0..225.0).contains(&y) {
                60
            } else if round(300.0, 390.0, 25.0) {
                120
            } else if round(300.0, 300.0, 120.0) {
                230
            } else {
                return Rgba([0, 0, 0, 0]);
            };
            Rgba([shade, shade, shade, 255])
        })
    }

    #[test]
    fn a_face_is_found_where_it_was_drawn_again() {
        let old = Shades::new(&picture(1.0, [0.0; 2], true));
        let guess = Alignment { scale: 1.0, offset: [0.0; 2] };
        for (scale, moved) in [(1.0, [0.0, 0.0]), (1.0, [31.0, -18.0]), (1.05, [12.0, 20.0]), (0.94, [-9.0, 25.0])] {
            // Without the hat, like a picture that was changed
            let new = Shades::new(&picture(scale, moved, false));
            let head = find(&old, &new, guess, [295.0, 305.0], 130.0, 100.0, 0.12).unwrap();
            for eye in [[250.0, 300.0], [340.0, 310.0]] {
                // The head first, then each eye close to it
                let way = find(&old, &new, head, eye, 40.0, 20.0, 0.06).unwrap();
                let (is, there) = (way.apply(eye), [0, 1].map(|i| eye[i] * scale + moved[i]));
                assert!((is[0] - there[0]).hypot(is[1] - there[1]) < 1.5, "{scale} {moved:?}: {is:?} {there:?}");
            }
        }
        // Nothing like it: better nothing than a wrong spot
        let other = RgbaImage::from_fn(600, 800, |x, _| Rgba([(x / 40 % 2 * 200) as u8, 90, 90, 255]));
        assert!(find(&old, &Shades::new(&other), guess, [295.0, 305.0], 130.0, 100.0, 0.12).is_none());
    }
}
