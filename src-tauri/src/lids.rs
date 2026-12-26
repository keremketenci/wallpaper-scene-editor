//! What is behind an open eye when it closes: the face without the eye, filled in from the skin around
//! it. The effect uncovers it from above and draws the closed lashes on it, see `motion/character_motion.frag`.

use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};

use crate::motion::{Eye, Point, dot, length, minus};

type Color = [f32; 3];

/// The closed lashes of an eye, taken from the open ones.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Lashes {
    pub color: [f64; 3],
    /// Upper and lower edge of the lashes at the first corner, then at the second one, in pixels from the
    /// line through both. The same if they end there.
    pub ends: [f64; 4],
}

/// Left, top, width and height of the part of the picture that changes when the eyes close.
pub fn area(eyes: &[Eye], size: [u32; 2]) -> [u32; 4] {
    let points = || eyes.iter().flat_map(|e| e.corners.into_iter().chain([e.top, e.bottom]));
    let room = eyes.iter().map(|e| e.axes().0).fold(0.0, f64::max) * 0.9;
    let edge = |i: usize, far: bool| {
        let all = points().map(|p| p[i]);
        let at = if far { all.fold(f64::MIN, f64::max) + room } else { all.fold(f64::MAX, f64::min) - room };
        at.round().clamp(0.0, f64::from(size[i])) as u32
    };
    let [x, y] = [0, 1].map(|i| edge(i, false).min(size[i].saturating_sub(1)));
    [x, y, edge(0, true).max(x + 1) - x, edge(1, true).max(y + 1) - y]
}

/// `part` is this `area` of the picture. Its alpha channel tells what is free, so not hair. The
/// one of the face is 255, or 128 where there is hair in front of the lashes.
pub fn close(part: &RgbaImage, area: [u32; 4], eyes: &[Eye]) -> (RgbaImage, Vec<Lashes>) {
    let mut face = RgbaImage::from_fn(part.width(), part.height(), |x, y| {
        let [r, g, b, _] = part.get_pixel(x, y).0;
        Rgba([r, g, b, 255])
    });
    let lashes = (0..eyes.len())
        .map(|i| Window::new(part, area, &eyes[i], eyes.iter().enumerate().find(|(k, _)| *k != i).map(|(_, e)| e)).close(&mut face))
        .collect();
    (face, lashes)
}

/// The surroundings of one eye.
struct Window<'a> {
    eye: &'a Eye,
    /// Which corner is the outer one, `None` if there is no other eye to tell it.
    outer: Option<usize>,
    /// Its place in the area.
    inside: [usize; 2],
    size: [usize; 2],
    colors: Vec<Color>,
    /// Not covered by hair.
    free: Vec<bool>,
    /// For each pixel: how far it is on the way between the corners, and how far below the line through them.
    places: Vec<Point>,
}

fn light(c: Color) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

/// The color in the middle of all, or at another part.
fn usual(all: &[Color], place: f32) -> Option<Color> {
    (!all.is_empty()).then(|| {
        [0, 1, 2].map(|n| {
            let mut row: Vec<f32> = all.iter().map(|c| c[n]).collect();
            row.sort_by(f32::total_cmp);
            row[((row.len() - 1) as f32 * place) as usize]
        })
    })
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl<'a> Window<'a> {
    fn new(part: &RgbaImage, area: [u32; 4], eye: &'a Eye, other: Option<&Eye>) -> Self {
        let outer = other.map(|o| {
            let away = |i: usize| length(minus(eye.corners[i], o.corners[0]));
            usize::from(away(1) > away(0))
        });
        let (width, right, down) = eye.axes();
        let points = [eye.corners[0], eye.corners[1], eye.top, eye.bottom];
        let start = [area[0], area[1]].map(f64::from);
        let end = [part.width(), part.height()];
        let at = |i: usize, far: f64| {
            let all = points.iter().map(|p| (p[i] - start[i]) * far.signum());
            let last = all.fold(f64::MIN, f64::max) * far.signum() + far * width;
            last.round().clamp(0.0, f64::from(end[i])) as usize
        };
        let inside = [at(0, -0.9), at(1, -0.9)];
        let size = [0, 1].map(|i| at(i, 0.9).saturating_sub(inside[i]));
        let from = [0, 1].map(|i| start[i] + inside[i] as f64);
        let mut window =
            Self { eye, outer, inside, size, colors: Vec::new(), free: Vec::new(), places: Vec::new() };
        for y in 0..size[1] {
            for x in 0..size[0] {
                let p = part.get_pixel((inside[0] + x) as u32, (inside[1] + y) as u32).0;
                window.colors.push([0, 1, 2].map(|n| f32::from(p[n]) / 255.0));
                window.free.push(p[3] > 190);
                let away = minus([from[0] + x as f64 + 0.5, from[1] + y as f64 + 0.5], eye.corners[0]);
                window.places.push([dot(away, right) / width, dot(away, down)]);
            }
        }
        window.drop_folds(width);
        window.drop_specks(width);
        window
    }

    /// The fold above the eye and remains of the lashes are sometimes painted as hair. Strands go on for
    /// a while across the eye, these only along it.
    fn drop_folds(&mut self, width: f64) {
        let (_, right, down) = self.eye.axes();
        let [w, h] = self.size;
        let long = width * 0.13;
        // Across the curve of the lid at a place, and a little to both sides of that
        let across = |x: f64| {
            let top = |x: f64| self.eye.depth(self.eye.top, x.clamp(0.0, 1.0));
            let slope = ((top(x + 0.05) - top(x - 0.05)) / (0.1 * width)).atan();
            [-35.0_f64, -17.0, 0.0, 17.0, 35.0].map(|turn| {
                let (sin, cos) = (turn.to_radians() - slope).sin_cos();
                [0, 1].map(|n| down[n] * cos + right[n] * sin)
            })
        };
        // How far it is painted from a pixel
        let run = |i: usize, [x, y]: Point| {
            let covered = |far: &f64| {
                let (x, y) = ((i % w) as f64 + x * far, (i / w) as f64 + y * far);
                let (x, y) = (x.round(), y.round());
                x >= 0.0 && y >= 0.0 && x < w as f64 && y < h as f64 && !self.free[y as usize * w + x as usize]
            };
            (1..=long.ceil() as u32).map(f64::from).take_while(covered).count() as f64
        };
        let folds: Vec<usize> = (0..self.free.len())
            .filter(|&i| {
                let [x, y] = self.places[i];
                let from = (y - self.eye.depth(self.eye.top, x)) / width;
                let near = (-0.1..1.1).contains(&x) && (-0.35..0.2).contains(&from);
                !self.free[i] && near && across(x).into_iter().all(|[x, y]| run(i, [x, y]) + run(i, [-x, -y]) + 1.0 < long)
            })
            .collect();
        folds.into_iter().for_each(|i| self.free[i] = true);
    }

    /// Single spots of paint are lines of the face, not hair.
    fn drop_specks(&mut self, width: f64) {
        let [w, count] = [self.size[0], self.free.len()];
        let mut seen = self.free.clone();
        for first in 0..count {
            if seen[first] {
                continue;
            }
            seen[first] = true;
            let mut spot = vec![first];
            let mut next = 0;
            while let Some(&i) = spot.get(next) {
                next += 1;
                let near = [(i % w > 0).then(|| i - 1), (i % w + 1 < w).then_some(i + 1), i.checked_sub(w), Some(i + w)];
                for k in near.into_iter().flatten().filter(|&k| k < count) {
                    if !seen[k] {
                        seen[k] = true;
                        spot.push(k);
                    }
                }
            }
            if (spot.len() as f64) < width * width * 0.012 {
                spot.into_iter().for_each(|i| self.free[i] = true);
            }
        }
    }

    /// Thin strands that hang down across the whole open eye. They stay there when it closes.
    fn across(&self) -> Vec<bool> {
        let (width, ..) = self.eye.axes();
        let [w, count] = [self.size[0], self.free.len()];
        // How far above the upper lid, and how far below the lower one
        let away = |i: usize| {
            let [x, y] = self.places[i];
            [self.eye.depth(self.eye.top, x) - y, y - self.eye.depth(self.eye.bottom, x)].map(|n| n / width)
        };
        let painted = |i: usize| {
            let [above, below] = away(i);
            !self.free[i] && (0.08..0.92).contains(&self.places[i][0]) && above < 0.12 && below < 0.1
        };
        let mut seen: Vec<bool> = (0..count).map(|i| !painted(i)).collect();
        let mut across = vec![false; count];
        for first in 0..count {
            if seen[first] {
                continue;
            }
            seen[first] = true;
            let mut spot = vec![first];
            let mut next = 0;
            while let Some(&i) = spot.get(next) {
                next += 1;
                let near = [(i % w > 0).then(|| i - 1), (i % w + 1 < w).then_some(i + 1), i.checked_sub(w), Some(i + w)];
                for k in near.into_iter().flatten().filter(|&k| k < count) {
                    if !seen[k] {
                        seen[k] = true;
                        spot.push(k);
                    }
                }
            }
            let ends = [0, 1].map(|n| spot.iter().map(|&i| away(i)[n]).fold(f64::MIN, f64::max));
            let last = spot.iter().map(|i| i / w).max().unwrap_or(0);
            let rows = last + 1 - first / w; // It starts at its first row
            if ends[0] > 0.08 && ends[1] > 0.05 && (spot.len() as f64) < rows as f64 * width * 0.12 {
                spot.into_iter().for_each(|i| across[i] = true);
            }
        }
        across
    }

    /// Everything within a distance of the marked pixels.
    fn grown(&self, marked: &[bool], reach: f64) -> Vec<bool> {
        let [w, h] = self.size;
        let r = reach.round() as usize;
        let pass = |from: &[bool], count: usize, step: usize, lines: usize, next: usize| {
            let mut to = vec![false; from.len()];
            for line in 0..lines {
                let at = |i: usize| line * next + i * step;
                let mut last = None;
                for i in 0..count + r {
                    if i < count && from[at(i)] {
                        last = Some(i);
                    }
                    if i >= r && last.is_some_and(|l| l + 2 * r >= i) {
                        to[at(i - r)] = true;
                    }
                }
            }
            to
        };
        pass(&pass(marked, w, 1, h, w), h, w, w, 1)
    }

    fn is_skin(&self, skin: Color) -> Vec<bool> {
        let whole = |c: Color| c.iter().sum::<f32>() / 3.0 + 0.01;
        let b = whole(skin);
        let full = skin.map(|n| n / b - 1.0);
        let much = full.iter().map(|n| n * n).sum::<f32>().sqrt().max(0.01);
        // Shadows and blushing cheeks have the same tint, only less or more of it
        let test = |c: &Color| {
            let a = whole(*c);
            let tint = c.map(|n| n / a - 1.0);
            let part = tint.iter().zip(full).map(|(t, f)| t * f).sum::<f32>() / much;
            let other = tint.iter().zip(full).map(|(t, f)| (t - f / much * part).powi(2)).sum::<f32>().sqrt();
            other < 0.1 && part > (much * 0.35).max((much * 0.62).min(0.15)) && part < much + 0.14 && a > b * 0.62 && a < b * 1.35
        };
        self.colors.iter().map(test).collect()
    }

    fn close(&self, face: &mut RgbaImage) -> Lashes {
        let (width, ..) = self.eye.axes();
        let count = self.colors.len();
        let (top, bottom) = (|x: f64| self.eye.depth(self.eye.top, x), |x: f64| self.eye.depth(self.eye.bottom, x));
        let below: Vec<Color> = (0..count)
            .filter(|&i| {
                let [x, y] = self.places[i];
                self.free[i] && (0.0..=1.0).contains(&x) && (width * 0.1..width * 0.32).contains(&(y - bottom(x)))
            })
            .map(|i| self.colors[i])
            .collect();
        let skin = usual(&below, 0.5).unwrap_or([0.85, 0.7, 0.63]);
        let looks = self.is_skin(skin);
        let lashes = self.lashes(&looks, light(skin), width);
        let ink = lashes.color.map(|c| c as f32);
        let mut strands: Vec<Color> = (0..count).filter(|&i| !self.free[i]).map(|i| self.colors[i]).collect();
        strands.sort_by(|a, b| light(*a).total_cmp(&light(*b)));
        let usual_hair = usual(&strands, 0.5).unwrap_or(ink);
        let dark = light(ink) + (light(usual_hair) - light(ink)) * 0.5;
        // Beside a thin strand some of the face is painted too, and some of the eye. That is not hair
        let crossing = self.across();
        let across: Vec<bool> = (0..count).map(|i| crossing[i] && !looks[i]).collect();
        let most = light(usual_hair).max(light(ink)) + 0.08;
        // Hair, together with the thin line around it. Lashes over hair are often painted as hair too, and the
        // line is often left out
        let bright: Vec<bool> = (0..count).map(|i| !self.free[i] && !crossing[i] && light(self.colors[i]) > dark).collect();
        let lined = self.grown(&bright, (width * 0.02).max(1.0));
        let is_hair: Vec<bool> = (0..count)
            .map(|i| {
                if across[i] {
                    return true;
                }
                let [x, y] = self.places[i];
                let lash = (-0.1..1.1).contains(&x) && y > top(x) - width * 0.1 && y < bottom(x) + width * 0.05;
                match light(self.colors[i]) > dark {
                    true => bright[i],
                    false if lash => false,
                    false => lined[i] || (!self.free[i] && !(-0.1..1.1).contains(&x)) || (!self.free[i] && y < top(x) - width * 0.2),
                }
            })
            .collect();
        let free: Vec<bool> = is_hair.iter().map(|h| !h).collect();
        let hidden = self.grown(&is_hair, (width * 0.018).max(1.0));

        // The eye, and the lashes that reach out of it. Strands and brows further away stay, and lashes that
        // go on behind a corner
        let goes_on = [lashes.ends[..2] != [0.0; 2], lashes.ends[2..] != [0.0; 2]];
        // How far above the lid. At the nose the lashes are thick where the arch of the lid is still low
        let above = |x: f64| {
            let from_nose = self.outer.map_or(1.0, |o| if o == 0 { 1.0 - x } else { x });
            0.2 + 0.14 * (1.0 - smoothstep(0.0, 0.35, from_nose))
        };
        let mut gone: Vec<bool> = (0..count)
            .map(|i| {
                let [x, y] = self.places[i];
                free[i] && (0.0..=1.0).contains(&x) && y > top(x) - width * 0.05 && y < bottom(x) + width * 0.02
            })
            .collect();
        let mut open: Vec<usize> = (0..count).filter(|&i| gone[i]).collect();
        let w = self.size[0];
        while let Some(i) = open.pop() {
            let near = [i.checked_sub(1), Some(i + 1), i.checked_sub(w), Some(i + w)];
            for k in near.into_iter().flatten().filter(|&k| k < count) {
                let [x, y] = self.places[k];
                let past = if x < 0.0 { !goes_on[0] } else if x > 1.0 { !goes_on[1] } else { true };
                // Towards the nose lashes and lines of the lid go on further
                let far = |corner: usize| if self.outer.is_some_and(|o| o != corner) { 0.3 } else { 0.14 };
                let past = (-far(0)..1.0 + far(1)).contains(&x) && (past || light(self.colors[k]) > light(skin) * 0.6);
                // Lower lashes end at the corners
                let lower = width * (0.02 + 0.11 * (4.0 * x.min(1.0 - x)).clamp(0.0, 1.0));
                let reaches = past && y > top(x) - width * above(x) && y < bottom(x) + lower;
                if !gone[k] && reaches && free[k] && !looks[k] {
                    gone[k] = true;
                    open.push(k);
                }
            }
        }

        // Behind the outer corner may be something else than skin or painted hair, like the shadow in the hair.
        // What would be there is not known, so the end of the lashes stays
        let is_end = |i: usize| self.outer.is_some_and(|o| if o == 0 { self.places[i][0] < 0.2 } else { self.places[i][0] > 0.8 });
        let count_near = |is: &dyn Fn(usize) -> bool| {
            let marked: Vec<f32> = (0..count).map(|i| if !gone[i] && free[i] && is(i) { 1.0 } else { 0.0 }).collect();
            self.blurred(&self.blurred(&marked, (width * 0.08).max(2.0)), (width * 0.08).max(2.0))
        };
        let is_other = |i: usize| !looks[i] && light(self.colors[i]) < light(skin) * 0.6 && light(self.colors[i]) > light(ink) + 0.1;
        let (skin_near, other_near) = (count_near(&|i| looks[i]), count_near(&is_other));
        let others: Vec<Color> = (0..count)
            .filter(|&i| is_end(i) && !gone[i] && free[i] && is_other(i) && self.places[i][1].abs() < width * 0.3)
            .map(|i| self.colors[i])
            .collect();
        let shadow = if (others.len() as f64) < width * width * 0.01 { None } else { usual(&others, 0.5) };
        for i in (0..count).filter(|&i| gone[i] && is_end(i)).collect::<Vec<_>>() {
            let same = shadow.is_some_and(|c| (0..3).all(|n| (self.colors[i][n] - c[n]).abs() < 0.07));
            let x = self.places[i][0];
            let tail = shadow.is_some() && !(0.1..0.9).contains(&x);
            gone[i] = !same && !tail && (other_near[i] < 0.03 || other_near[i] < skin_near[i]);
        }

        // Together with the soft edge of what was found
        let lash: Vec<bool> = (0..count).map(|i| gone[i] && light(self.colors[i]) < dark).collect();
        let lash = self.grown(&lash, (width * 0.012).max(1.0));
        let gone: Vec<bool> =
            self.grown(&gone, (width * 0.02).max(1.0)).iter().enumerate().map(|(i, g)| *g && !across[i] && (free[i] || lash[i])).collect();

        // The line around the hair is drawn again next to it, a half would leave single dark dots
        let next = self.grown(&gone, (width * 0.035).max(2.0));
        let line: Vec<bool> = (0..count).map(|i| !gone[i] && !across[i] && next[i] && is_hair[i] && !bright[i] && self.places[i][1] > top(self.places[i][0]) - width * 0.2).collect();
        let gone: Vec<bool> = gone.iter().zip(&line).map(|(g, l)| *g || *l).collect();

        // The skin that can be trusted: no lines, nor the soft edge around them
        let spoiled: Vec<bool> = (0..count).map(|i| gone[i] || !looks[i]).collect();
        let spoiled = self.grown(&spoiled, (width * 0.025).max(1.0));
        let known: Vec<bool> = (0..count).map(|i| !spoiled[i] && !hidden[i]).collect();
        let near: Vec<Color> = (0..count).filter(|&i| known[i]).map(|i| self.colors[i]).collect();
        let mut sorted = near;
        sorted.sort_by(|a, b| light(*a).total_cmp(&light(*b)));
        // The light skin of the face, not its shadows and not its shine
        let part = |n: f32| (sorted.len() as f32 * n) as usize;
        let tone = if sorted.len() < 40 { skin } else { usual(&sorted[part(0.55)..part(0.9)], 0.5).unwrap_or(skin) };
        let filled = self.filled(&known, tone, width);

        // Strands go on behind the lashes and in front of the lid like they came there
        let strand: Vec<bool> = (0..count).map(|i| !gone[i] && bright[i]).collect();
        let hair = Level::pyramid(self.size, self.colors.clone(), strand).fill(usual_hair, 0.0);
        // Where the eye itself can be seen there is no hair in front of it
        let unclear: Vec<bool> = (0..count)
            .map(|i| {
                let [x, y] = self.places[i];
                let open = (0.06..0.94).contains(&x) && y > top(x) + (bottom(x) - top(x)) * 0.45 && y < bottom(x);
                gone[i] && !open && (lash[i] || line[i] || !(0.1..0.9).contains(&x))
            })
            .collect();
        let seen: Vec<bool> = (0..count).map(|i| is_hair[i] && !gone[i]).collect();
        let front = self.continued(&unclear, &seen, width);
        // No bumps where many strands meet the outer corner
        let mut front = front;
        for _ in 0..4 {
            let even = self.blurred(&front.iter().map(|f| if *f { 1.0 } else { 0.0 }).collect::<Vec<_>>(), (width * 0.05).max(2.0));
            for i in (0..count).filter(|&i| gone[i] && is_end(i)) {
                front[i] = even[i] > 0.5;
            }
        }
        let front: Vec<f32> = front.iter().map(|f| if *f { 1.0 } else { 0.0 }).collect();
        let front: Vec<f32> = self
            .blurred(&self.blurred(&front, (width * 0.018).max(2.0)), (width * 0.018).max(1.0))
            .iter()
            .map(|f| smoothstep(0.25, 0.75, f64::from(*f)) as f32)
            .collect();
        let line = self.blurred(&front, (width * 0.012).max(1.0));
        let near_gone = self.grown(&gone, (width * 0.03).max(2.0));

        // Soft edge towards the skin that stays
        let edge = (width * 0.03).max(1.5);
        let wide = self.grown(&gone, edge);
        let soft = self.blurred(&wide.iter().map(|g| if *g { 1.0 } else { 0.0 }).collect::<Vec<_>>(), edge * 0.5);
        for i in 0..count {
            let [x, y] = self.places[i];
            let at = [(self.inside[0] + i % w) as u32, (self.inside[1] + i / w) as u32];
            let pixel = face.get_pixel_mut(at[0], at[1]);
            let shines = across[i] && light(self.colors[i]) > most;
            let own = |n: usize| if shines { (usual_hair[n] + ink[n]) / 2.0 } else { self.colors[i][n] };
            if !near_gone[i] {
                if shines {
                    (0..3).for_each(|n| pixel.0[n] = (own(n) * 255.0).round().clamp(0.0, 255.0) as u8);
                }
                // The other eye may be in this window too: nothing of it is put back
                if !self.free[i] && (-0.3..1.3).contains(&x) {
                    pixel.0[3] = 128;
                }
                continue;
            }
            let side = |away: f64, goes_on: bool| if goes_on { smoothstep(-0.03, 0.02, away) } else { 1.0 };
            let ends = side(x, goes_on[0]) * side(1.0 - x, goes_on[1]);
            // Shadows of the brow may reach up to the end of what is looked at
            let ends = ends * smoothstep(-above(x), 0.11 - above(x), (y - top(x)) / width);
            let part = if gone[i] { ends } else if hidden[i] { 0.0 } else { f64::from(soft[i]) * ends };
            let covers = f64::from(front[i]);
            let at_edge = f64::from(line[i]);
            let outline = smoothstep(0.05, 0.35, at_edge) * (1.0 - smoothstep(0.55, 0.95, at_edge));
            // The fold of the lid
            let fold = 1.0 - smoothstep(0.4, 1.6, (y - top(x)).abs() / (width * 0.009).max(0.7));
            let fold = fold * smoothstep(0.1, 0.4, x) * smoothstep(0.05, 0.3, 1.0 - x) * (1.0 - covers) * 0.4;
            let color = [0, 1, 2].map(|n| {
                let c = f64::from(own(n));
                let skin = f64::from(filled[i][n]) * (1.0 - fold) + f64::from(tone[n] * 0.5 + ink[n] * 0.2) * fold;
                let hair = if gone[i] { f64::from(hair[i][n]) } else { c };
                let behind = skin * (1.0 - covers) + hair * covers;
                let c = c + (behind + (f64::from(ink[n]) - behind) * outline * 0.85 - c) * part;
                (c * 255.0).round().clamp(0.0, 255.0) as u8
            });
            let front = if across[i] { 128 } else { ((255.0 - covers * 127.0).round() as u8).min(pixel.0[3]) };
            *pixel = Rgba([color[0], color[1], color[2], front]);
        }

        // Where the new part meets the old one, single pixels of a line would be left as dots
        let stays: Vec<bool> = gone.iter().map(|g| !g).collect();
        let (new, old) = (self.grown(&gone, 1.0), self.grown(&stays, 1.0));
        let seam: Vec<bool> = (0..count).map(|i| new[i] && old[i] && hidden[i]).collect();
        for _ in 0..if width > 90.0 { 2 } else { 1 } {
            self.soften(face, &seam);
        }
        lashes
    }

    /// Mixes the marked pixels with the ones around them.
    fn soften(&self, face: &mut RgbaImage, marked: &[bool]) {
        let [w, h] = self.size;
        let before = face.clone();
        for i in (0..marked.len()).filter(|&i| marked[i]) {
            let (x, y) = (i % w, i / w);
            if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
                continue;
            }
            let at = [(self.inside[0] + x) as u32, (self.inside[1] + y) as u32];
            let mut sum = [8_u32; 4];
            for (dy, row) in [[1, 2, 1], [2, 4, 2], [1, 2, 1]].iter().enumerate() {
                for (dx, much) in row.iter().enumerate() {
                    let p = before.get_pixel(at[0] + dx as u32 - 1, at[1] + dy as u32 - 1).0;
                    (0..4).for_each(|n| sum[n] += u32::from(p[n]) * much);
                }
            }
            *face.get_pixel_mut(at[0], at[1]) = Rgba(sum.map(|n| (n / 16) as u8));
        }
    }

    /// Whether there is hair in the `unclear` part: strands go on straight if they come out on the other side,
    /// otherwise they get thin and end.
    fn continued(&self, unclear: &[bool], is_hair: &[bool], width: f64) -> Vec<bool> {
        let [w, h] = self.size;
        let near = self.grown(unclear, width * 0.2);
        // Which way the strands run: across the strongest changes of light and at their edges
        let value = |i: usize| light(self.colors[i]) + if is_hair[i] { 0.0 } else { 0.5 };
        let mut known = vec![false; is_hair.len()];
        let mut ways = vec![[0.0_f32; 3]; is_hair.len()];
        for y in 1..h.saturating_sub(1) {
            for x in 1..w.saturating_sub(1) {
                let i = y * w + x;
                if near[i] && is_hair[i] && [i - 1, i + 1, i - w, i + w].iter().all(|&k| !unclear[k]) {
                    let (dx, dy) = (value(i + 1) - value(i - 1), value(i + w) - value(i - w));
                    ways[i] = [dx * dx, dx * dy, dy * dy];
                    known[i] = true;
                }
            }
        }
        let reach = (width * 0.03).max(1.0);
        let mut parts = [0, 1, 2].map(|n| self.blurred(&ways.iter().map(|v| v[n]).collect::<Vec<_>>(), reach));
        for part in &mut parts {
            *part = self.blurred(part, reach);
        }
        let ways: Vec<Color> = (0..ways.len()).map(|i| [parts[0][i], parts[1][i], parts[2][i]]).collect();
        let ways = Level::pyramid(self.size, ways, known).fill([0.0; 3], 0.0);
        let (_, right, down) = self.eye.axes();
        let at = |p: Point| {
            let (x, y) = (p[0].round(), p[1].round());
            (x >= 0.0 && y >= 0.0 && x < w as f64 && y < h as f64).then(|| y as usize * w + x as usize)
        };
        // From a pixel to the end of the unclear part, if there is hair
        let end = |from: Point, way: Point, most: f64| {
            let step = |n: f64| [from[0] + way[0] * n, from[1] + way[1] * n];
            let mut n = 1.0;
            while n <= most {
                let i = at(step(n))?;
                if !unclear[i] {
                    return (is_hair[i] && at(step(n + 1.5)).is_some_and(|i| is_hair[i])).then_some(n);
                }
                n += 1.0;
            }
            None
        };
        (0..is_hair.len())
            .map(|i| {
                if !unclear[i] {
                    return is_hair[i];
                }
                let from = [(i % w) as f64, (i / w) as f64];
                let [a, b, c] = ways[i].map(f64::from);
                let turn = 0.5 * (2.0 * b).atan2(a - c) + std::f64::consts::FRAC_PI_2;
                // Down, and never along the lid
                let turn = [turn.cos(), turn.sin()];
                let side = dot(turn, right) / dot(turn, down).abs().max(1e-6) * dot(turn, down).signum();
                let side = side.clamp(-1.2, 1.2).atan();
                let way = |turn: f64| [0, 1].map(|n| down[n] * (side + turn).cos() + right[n] * (side + turn).sin());
                let through = [0.0, -0.2, 0.2, -0.4, 0.4].iter().any(|turn| {
                    let [x, y] = way(*turn);
                    end(from, [x, y], width * 0.45).is_some() && end(from, [-x, -y], width * 0.45).is_some()
                });
                let [x, y] = way(0.0);
                through
                    || end(from, [-x, -y], width * 0.09).is_some_and(|n| {
                        let start = [from[0] - x * (n + 1.0), from[1] - y * (n + 1.0)];
                        [-1.0, 1.0].iter().all(|s| {
                            let side = s * (n * 0.45 + width * 0.004);
                            at([start[0] - y * side, start[1] + x * side]).is_some_and(|i| is_hair[i])
                        })
                    })
            })
            .collect()
    }

    /// Color and ends of the lashes.
    fn lashes(&self, looks: &[bool], bright: f32, width: f64) -> Lashes {
        let mut dark: Vec<Color> = Vec::new();
        for (i, [x, y]) in self.places.iter().enumerate() {
            let from = y - self.eye.depth(self.eye.top, *x);
            if self.free[i] && (0.1..0.9).contains(x) && from > 0.0 && from < width * 0.12 {
                dark.push(self.colors[i]);
            }
        }
        dark.sort_by(|a, b| light(*a).total_cmp(&light(*b)));
        dark.truncate(dark.len() / 3);
        let color = usual(&dark, 0.5).unwrap_or([0.06, 0.05, 0.06]);
        let limit = light(color) + (bright - light(color)) * 0.4;
        // How far up and down it is dark at a corner, without a gap
        let end = |at: f64| {
            let mut rows: Vec<(f64, bool)> = (0..self.colors.len())
                .filter(|&i| (self.places[i][0] - at).abs() * width < 0.75 && self.places[i][1].abs() < width * 0.16)
                .map(|i| (self.places[i][1], self.free[i] && !looks[i] && light(self.colors[i]) < limit))
                .collect();
            rows.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut best = [0.0, 0.0];
            let mut start = None;
            for (y, dark) in rows {
                if !dark {
                    start = None;
                    continue;
                }
                let first = *start.get_or_insert(y);
                if y - first > best[1] - best[0] {
                    best = [first, y];
                }
            }
            best
        };
        // Lashes that end near the corner get thin there
        let joined = |at: f64, beyond: f64| if end(beyond) == [0.0; 2] { [0.0; 2] } else { end(at) };
        let ([a, b], [c, d]) = (joined(0.02, -0.12), joined(0.98, 1.12));
        // Only at the outer corner
        let limit = |[from, to]: [f64; 2]| [from.max(-width * 0.05), to.min(width * 0.05)];
        let first = self.outer.map_or(b - a > d - c, |outer| outer == 0);
        let ([a, b], [c, d]) = if first { (limit([a, b]), [0.0; 2]) } else { ([0.0; 2], limit([c, d])) };
        Lashes { color: color.map(f64::from), ends: [a, b, c, d] }
    }

    fn blurred(&self, values: &[f32], reach: f64) -> Vec<f32> {
        let [w, h] = self.size;
        let r = reach.round().max(1.0) as isize;
        let pass = |from: &[f32], x: isize, y: isize| -> Vec<f32> {
            (0..from.len())
                .map(|i| {
                    let (at_x, at_y) = ((i % w) as isize, (i / w) as isize);
                    let sum: f32 = (-r..=r)
                        .map(|k| {
                            let (px, py) = ((at_x + k * x).clamp(0, w as isize - 1), (at_y + k * y).clamp(0, h as isize - 1));
                            from[py as usize * w + px as usize]
                        })
                        .sum();
                    sum / (2 * r + 1) as f32
                })
                .collect()
        };
        pass(&pass(values, 1, 0), 0, 1)
    }

    /// Lets the known colors run into the gaps. The further away they are, the more it becomes the `tone`
    /// of the face: a shadow above an eye does not go down to the lower lid.
    fn filled(&self, known: &[bool], tone: Color, width: f64) -> Vec<Color> {
        Level::pyramid(self.size, self.colors.clone(), known.to_vec()).fill(tone, 1.0 / (width * 0.18).powi(2) as f32)
    }
}

/// From fine to coarse, so that colors reach the middle of a large gap quickly.
struct Pyramid(Vec<Level>);

impl Pyramid {
    fn fill(&self, tone: Color, pull: f32) -> Vec<Color> {
        let mut found: Option<(Vec<Color>, [usize; 2])> = None;
        for (i, level) in self.0.iter().enumerate().rev() {
            let pull = pull * (1_u32 << (2 * i)) as f32;
            found = Some((level.fill(found.as_ref(), tone, pull), level.size));
        }
        found.map(|f| f.0).unwrap_or_default()
    }
}

struct Level {
    size: [usize; 2],
    colors: Vec<Color>,
    known: Vec<bool>,
}

impl Level {
    fn pyramid(size: [usize; 2], colors: Vec<Color>, known: Vec<bool>) -> Pyramid {
        let mut steps = vec![Self { size, colors, known }];
        while steps.last().is_some_and(|l| l.size.iter().all(|n| *n > 24)) {
            let smaller = steps[steps.len() - 1].half();
            steps.push(smaller);
        }
        Pyramid(steps)
    }
    fn half(&self) -> Self {
        let [w, h] = self.size;
        let size = [w.div_ceil(2), h.div_ceil(2)];
        let mut half = Self { size, colors: Vec::new(), known: Vec::new() };
        for y in 0..size[1] {
            for x in 0..size[0] {
                let four = [[0, 0], [1, 0], [0, 1], [1, 1]].map(|[a, b]| [2 * x + a, 2 * y + b]);
                let all: Vec<Color> = four
                    .iter()
                    .filter(|p| p[0] < w && p[1] < h && self.known[p[1] * w + p[0]])
                    .map(|p| self.colors[p[1] * w + p[0]])
                    .collect();
                let n = all.len().max(1) as f32;
                half.known.push(!all.is_empty());
                half.colors.push([0, 1, 2].map(|c| all.iter().map(|a| a[c]).sum::<f32>() / n));
            }
        }
        half
    }

    fn fill(&self, coarse: Option<&(Vec<Color>, [usize; 2])>, tone: Color, pull: f32) -> Vec<Color> {
        let [w, h] = self.size;
        let mut now: Vec<Color> = (0..w * h)
            .map(|i| match coarse {
                _ if self.known[i] => self.colors[i],
                Some((colors, size)) => colors[(i / w / 2).min(size[1] - 1) * size[0] + (i % w / 2).min(size[0] - 1)],
                None => tone,
            })
            .collect();
        for _ in 0..if coarse.is_some() { 24 } else { 200 } {
            for odd in 0..2 {
                for y in 0..h {
                    for x in ((y + odd) % 2..w).step_by(2) {
                        let i = y * w + x;
                        if self.known[i] {
                            continue;
                        }
                        let near = [now[if x > 0 { i - 1 } else { i }], now[if x + 1 < w { i + 1 } else { i }],
                            now[if y > 0 { i - w } else { i }], now[if y + 1 < h { i + w } else { i }]];
                        now[i] = [0, 1, 2].map(|n| {
                            (near.iter().map(|c| c[n]).sum::<f32>() + pull * tone[n]) / (4.0 + pull)
                        });
                    }
                }
            }
        }
        now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_eye_has_the_color_of_the_skin_and_not_of_the_hair() {
        // An eye below gray hair, which is painted, on a face with a light shadow above
        let eye = Eye { corners: [[60.0, 80.0], [140.0, 80.0]], top: [100.0, 60.0], bottom: [100.0, 95.0], lashes: None };
        let size = [200, 160];
        let is_hair = |x: u32, y: u32| y < 45 || x < 50 || (x > 120 && y < 62);
        let picture = RgbaImage::from_fn(size[0], size[1], |x, y| {
            let along = (f64::from(x) - 60.0) / 80.0;
            let inside = (0.0..=1.0).contains(&along);
            let from_top = f64::from(y) - 80.0 - eye.depth(eye.top, along);
            Rgba(match () {
                _ if is_hair(x, y) => [190, 180, 184, 0],
                _ if inside && (0.0..12.0).contains(&from_top) => [20, 12, 14, 255],
                _ if inside && from_top > 0.0 && f64::from(y) < 80.0 + eye.depth(eye.bottom, along) => [40, 90, 220, 255],
                _ if y < 75 => [205, 160, 148, 255],
                _ => [232, 186, 172, 255],
            })
        });
        let area = area(std::slice::from_ref(&eye), size);
        assert_eq!(area, [0, 0, 200, 160]);
        let (face, lashes) = close(&picture, area, std::slice::from_ref(&eye));
        for (x, y) in [(80, 80), (100, 70), (100, 80), (100, 90), (115, 85), (125, 80)] {
            let [r, g, b, front] = face.get_pixel(x, y).0;
            assert!(r > 200 && r - g > 30 && g > b && front == 255, "{x} {y}: {:?}", [r, g, b, front]);
        }
        // Hair and cheeks stay as they are
        assert_eq!(face.get_pixel(40, 110).0, [190, 180, 184, 128]);
        assert_eq!(face.get_pixel(100, 130).0, [232, 186, 172, 255]);
        assert!(lashes[0].color.iter().all(|c| *c < 0.1), "{lashes:?}");
    }

    #[test]
    fn a_strand_ends_thin_where_the_lashes_were() {
        // A gray strand comes down to the lashes, another one goes on in front of the outer corner
        let eye = Eye { corners: [[60.0, 80.0], [160.0, 80.0]], top: [110.0, 60.0], bottom: [110.0, 100.0], lashes: None };
        let other = Eye { corners: [[260.0, 80.0], [340.0, 80.0]], ..eye.clone() };
        let size = [400, 200];
        let picture = RgbaImage::from_fn(size[0], size[1], |x, y| {
            let along = (f64::from(x) - 60.0) / 100.0;
            let from_top = f64::from(y) - 80.0 - eye.depth(eye.top, along);
            let is_eye = (0.0..=1.0).contains(&along) && from_top > 0.0 && f64::from(y) < 80.0 + eye.depth(eye.bottom, along);
            Rgba(match () {
                _ if is_eye && from_top < 12.0 => [20, 12, 14, 255],
                _ if is_eye && x > 68 => [40, 90, 220, 255],
                _ if x < 68 || ((104..116).contains(&x) && y < 66) => [190, 180, 184, 0],
                _ => [232, 186, 172, 255],
            })
        });
        let eyes = [eye, other];
        let area = area(&eyes, size);
        let (face, _) = close(&picture, area, &eyes);
        let is_hair = |x: u32, y: u32| {
            let [r, g, _, _] = face.get_pixel(x - area[0], y - area[1]).0;
            r.abs_diff(g) < 25
        };
        assert!(is_hair(110, 52) && !is_hair(110, 78) && !is_hair(98, 66) && !is_hair(122, 66));
        assert!(is_hair(62, 90) && is_hair(62, 60) && !is_hair(80, 80) && !is_hair(140, 80));
    }

    #[test]
    fn a_thin_strand_across_the_eye_stays_when_it_closes() {
        let eye = Eye { corners: [[60.0, 80.0], [160.0, 80.0]], top: [110.0, 60.0], bottom: [110.0, 100.0], lashes: None };
        let size = [220, 180];
        // As dark as the lashes; a painted patch of lashes at the side is not a strand
        let picture = |strand: bool| {
            RgbaImage::from_fn(size[0], size[1], |x, y| {
                let along = (f64::from(x) - 60.0) / 100.0;
                let from_top = f64::from(y) - 80.0 - eye.depth(eye.top, along);
                let is_eye = (0.0..=1.0).contains(&along) && from_top > 0.0 && f64::from(y) < 80.0 + eye.depth(eye.bottom, along);
                Rgba(match () {
                    _ if strand && (108..112).contains(&x) && y < 130 => [30, 20, 18, 0],
                    _ if y < 30 => [120, 80, 60, 0],
                    _ if is_eye && from_top < 10.0 => [20, 12, 14, if (130..145).contains(&x) { 0 } else { 255 }],
                    _ if is_eye => [40, 90, 220, 255],
                    _ => [232, 186, 172, 255],
                })
            })
        };
        let area = area(std::slice::from_ref(&eye), size);
        let closed = |strand: bool| {
            let part = image::imageops::crop_imm(&picture(strand), area[0], area[1], area[2], area[3]).to_image();
            let (face, _) = close(&part, area, std::slice::from_ref(&eye));
            move |x: u32, y: u32| face.get_pixel(x - area[0], y - area[1]).0
        };
        let (with, without) = (closed(true), closed(false));
        for y in [55, 62, 70, 80, 90, 98, 105] {
            assert_eq!(with(110, y), [30, 20, 18, 128], "{y}");
        }
        for (x, y) in [(100, 80), (120, 80), (135, 72), (90, 75)] {
            assert!(with(x, y)[0] > 200 && without(x, y)[0] > 200, "{x} {y}: {:?} {:?}", with(x, y), without(x, y));
        }
    }
}
