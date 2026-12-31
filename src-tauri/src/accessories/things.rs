//! Clothes touch each other, so what differs between two pictures is often one large part. This splits it
//! into things: a necklace, a strap and a top are three, even where they lie on each other.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};

use image::{GrayImage, RgbaImage};

use super::Colors;
use crate::mask;

/// A thing is at least this thick, half of it. Thinner ones are lines around it, or strings such as a necklace.
const THICK: u16 = 5;
/// The line around something is up to this wide.
const LINE: u16 = 9;
/// Next to it may be a shadow as wide as this, twice. What is only a little of it there is a string that ends at it.
const SHADOW: u16 = 6;
const STRING: usize = 25;
/// Smaller things belong to what is next to them.
const SMALLEST: usize = 150;
/// Colors that are at most this far apart are two shades of one thing.
const ALIKE: f32 = 15.0;
/// How well larger areas hold together, see `areas`.
const TOGETHER: f32 = 450.0;
const NONE: u32 = u32::MAX;

/// Connected sets that can be joined.
struct Sets(Vec<u32>);

impl Sets {
    fn new(n: usize) -> Self {
        Self((0..n as u32).collect())
    }
    fn of(&mut self, mut i: u32) -> u32 {
        while self.0[i as usize] != i {
            self.0[i as usize] = self.0[self.0[i as usize] as usize];
            i = self.0[i as usize];
        }
        i
    }
}

/// The picture as one line of pixels, and which of them count.
struct Field<'a> {
    w: usize,
    h: usize,
    inside: &'a [bool],
    colors: &'a Colors,
}

impl Field<'_> {
    /// The pixels left, right, above and below that count.
    fn around(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let (x, y, w) = (i % self.w, i / self.w, self.w);
        [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), (y > 0).then(|| i - w), (y + 1 < self.h).then_some(i + w)]
            .into_iter()
            .flatten()
            .filter(|n| self.inside[*n])
    }
    /// Gives the pixels without a label the one of the closest pixel that has one, up to some steps away. Every
    /// change of the color on the way makes it farther: the line around a belt is a part of the belt, even if a
    /// pendant hangs right above it.
    fn spread(&self, labels: &mut [u32], steps: u16) {
        let far = |a: usize, b: usize| {
            (0..3).map(|c| (self.colors.all[a][c] - self.colors.all[b][c]).abs()).fold(0.0, f32::max) as u32
        };
        let mut open = BinaryHeap::new();
        let add = |open: &mut BinaryHeap<_>, labels: &[u32], i: usize, way: u32, step: u16| {
            for n in self.around(i).filter(|n| labels[*n] == NONE) {
                open.push(Reverse((way + 8 + far(i, n), step, n as u32, labels[i])));
            }
        };
        for i in (0..labels.len()).filter(|i| labels[*i] != NONE) {
            add(&mut open, labels, i, 0, 1);
        }
        while let Some(Reverse((way, step, i, label))) = open.pop() {
            let i = i as usize;
            if labels[i] != NONE {
                continue;
            }
            labels[i] = label;
            if step < steps {
                add(&mut open, labels, i, way, step + 1);
            }
        }
    }
    /// The same for what lies along a label, not for strings that only end there.
    fn spread_along(&self, labels: &mut [u32], steps: u16) {
        let before = labels.to_vec();
        self.spread(labels, steps);
        let mut seen = vec![false; labels.len()];
        for start in 0..labels.len() {
            if seen[start] || before[start] != NONE || labels[start] == NONE {
                continue;
            }
            seen[start] = true;
            let mut all = vec![start];
            let mut next = 0;
            while next < all.len() {
                for n in self.around(all[next]) {
                    if !seen[n] && before[n] == NONE && labels[n] == labels[start] {
                        seen[n] = true;
                        all.push(n);
                    }
                }
                next += 1;
            }
            if all.len() < usize::from(steps) * STRING {
                all.iter().for_each(|i| labels[*i] = NONE);
            }
        }
    }
    /// Gives everything without a label that hangs together one of its own.
    fn gather(&self, labels: &mut [u32]) {
        for start in 0..labels.len() {
            if !self.inside[start] || labels[start] != NONE {
                continue;
            }
            labels[start] = start as u32;
            let mut open = vec![start];
            while let Some(i) = open.pop() {
                for n in self.around(i) {
                    if labels[n] == NONE {
                        labels[n] = start as u32;
                        open.push(n);
                    }
                }
            }
        }
    }
    /// How far each pixel is from another label or the end, at most 255.
    fn depth(&self, labels: &[u32]) -> Vec<u16> {
        let (w, h) = (self.w, self.h);
        let mut depth = vec![0u16; w * h];
        let mut look = |i: usize, all: [i64; 4]| {
            if labels[i] == NONE {
                return;
            }
            let (x, y) = ((i % w) as i64, (i / w) as i64);
            let mut least = if depth[i] == 0 { 255 } else { depth[i] };
            for (dx, dy) in [(all[0], all[1]), (0, all[1]), (all[2], all[1]), (all[0], 0)] {
                let (nx, ny) = (x + dx, y + dy);
                let n = (ny * w as i64 + nx) as usize;
                let out = nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 || labels[n] != labels[i];
                least = least.min(if out { 1 } else { depth[n].max(1) + 1 });
            }
            depth[i] = least;
        };
        for i in 0..w * h {
            look(i, [-1, -1, 1, 0]);
        }
        for i in (0..w * h).rev() {
            look(i, [1, 1, -1, 0]);
        }
        depth
    }
}

/// Splits the picture where its color changes more than it does inside of the areas around
/// (P. Felzenszwalb and D. Huttenlocher, "Efficient Graph-Based Image Segmentation").
fn areas(field: &Field) -> Vec<u32> {
    let (w, h, colors) = (field.w, field.h, field.colors);
    let mut edges: Vec<Vec<(u32, u32)>> = vec![Vec::new(); 256];
    for i in (0..w * h).filter(|i| field.inside[*i]) {
        let (right, below) = (i % w + 1 < w, i / w + 1 < h);
        for n in [right.then_some(i + 1), below.then_some(i + w)].into_iter().flatten().filter(|n| field.inside[*n]) {
            let d = (0..3).map(|c| (colors.all[i][c] - colors.all[n][c]).abs()).fold(0.0, f32::max);
            edges[(d as usize).min(255)].push((i as u32, n as u32));
        }
    }
    let mut sets = Sets::new(w * h);
    let mut size = vec![1u32; w * h];
    let mut most = vec![0f32; w * h];
    for (d, all) in edges.iter().enumerate() {
        for (a, b) in all {
            let (a, b) = (sets.of(*a), sets.of(*b));
            let room = |i: u32| most[i as usize] + TOGETHER / size[i as usize] as f32;
            if a != b && d as f32 <= room(a).min(room(b)) {
                sets.0[b as usize] = a;
                size[a as usize] += size[b as usize];
                most[a as usize] = d as f32;
            }
        }
    }
    (0..w * h).map(|i| if field.inside[i] { sets.of(i as u32) } else { NONE }).collect()
}

/// Lightness, green to red and blue to yellow, roughly like people see it.
fn lab(c: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = c.map(|n| (n / 255.0).max(0.0).powf(2.2));
    let f = |n: f32| if n > 0.008_856 { n.cbrt() } else { 7.787 * n + 16.0 / 116.0 };
    let x = f((0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.9505);
    let y = f(0.2126 * r + 0.7152 * g + 0.0722 * b);
    let z = f((0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.089);
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

/// Around what differs, in every direction: the edge of a line is too much like the skin to differ. Its double and one.
const RIM: u32 = 7;
/// Smaller holes in what differs are parts of it: there both pictures only happen to have the same color.
const HOLE: usize = 600;

/// The number of the thing on every pixel, from 1 on. 0 is not `found` and not at its edge. `sure`: without what is
/// only between two things, such as the skin between a pendant and a belt. It would carry one into the other.
pub(super) fn things(picture: &RgbaImage, found: &GrayImage, sure: &GrayImage) -> Vec<u16> {
    let (w, h) = (picture.width() as usize, picture.height() as usize);
    let colors = Colors::of(picture, [110; 3]).averaged(1);
    let all: Vec<bool> = found.iter().map(|v| *v > 0).collect();
    let there: Vec<bool> = all.iter().zip(sure.iter()).map(|(there, sure)| *there && *sure > 0).collect();
    let field = Field { w, h, inside: &there, colors: &colors };
    let mut labels = areas(&field);

    // Only what is thick enough is a thing of its own
    let depth = field.depth(&labels);
    let mut deepest = vec![0u16; w * h];
    for (i, l) in labels.iter().enumerate().filter(|(_, l)| **l != NONE) {
        deepest[*l as usize] = deepest[*l as usize].max(depth[i]);
    }
    for l in labels.iter_mut().filter(|l| **l != NONE && deepest[**l as usize] < THICK) {
        *l = NONE;
    }
    let cores = labels.clone();
    field.spread(&mut labels, LINE);
    field.spread_along(&mut labels, SHADOW);
    field.spread_along(&mut labels, SHADOW);
    join_alike(&field, &mut labels, &cores);

    // What is left are strings, each with everything that hangs together
    field.gather(&mut labels);
    let field = Field { w, h, inside: &all, colors: &colors };
    field.spread(&mut labels, 255);
    field.gather(&mut labels);
    join_small(&field, &mut labels);

    let mut size = vec![0u32; w * h];
    labels.iter().filter(|l| **l != NONE).for_each(|l| size[*l as usize] += 1);
    let mut all: Vec<usize> = (0..w * h).filter(|i| size[*i] > 0).collect();
    all.sort_by_key(|i| Reverse(size[*i]));
    let mut number = vec![0u16; w * h];
    for (n, i) in all.iter().enumerate() {
        number[*i] = (n + 1).min(u16::MAX.into()) as u16;
    }
    let mut out: Vec<u16> = labels.iter().map(|l| if *l == NONE { 0 } else { number[*l as usize] }).collect();
    with_rims(&mut out, found);
    out
}

/// Gives the pixels right around the things, and small holes in them, to the closest one. So what is chosen has clean
/// edges, and nothing has to be added to it later that nobody saw.
fn with_rims(things: &mut [u16], found: &GrayImage) {
    let (w, h) = (found.width() as usize, found.height() as usize);
    let found = mask::above(found, 0);
    let holes = mask::keep_parts(&mask::invert(&found), |size, edge| !edge && size < HOLE);
    let room = mask::either(&mask::grow(&found, RIM), &holes);
    let mut now: Vec<usize> = (0..things.len()).filter(|i| things[*i] > 0).collect();
    while !now.is_empty() {
        let mut next = Vec::new();
        for i in now {
            let (x, y) = (i % w, i / w);
            let around = [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), (y > 0).then(|| i - w), (y + 1 < h).then_some(i + w)];
            for n in around.into_iter().flatten() {
                if things[n] == 0 && room.as_raw()[n] > 0 {
                    things[n] = things[i];
                    next.push(n);
                }
            }
        }
        now = next;
    }
}

/// Pairs of labels that touch each other with the number of pixels where they do, and how long the edge of each label is.
fn borders(field: &Field, labels: &[u32]) -> (Vec<(u32, u32, u32)>, Vec<u32>) {
    let mut pairs = Vec::new();
    let mut edge = vec![0u32; labels.len()];
    for (i, l) in labels.iter().enumerate().filter(|(_, l)| **l != NONE) {
        let same = field.around(i).filter(|n| labels[*n] == *l).count();
        if same < 4 {
            edge[*l as usize] += 1;
        }
        for n in [i + 1, i + field.w] {
            if n < labels.len() && (n != i + 1 || n % field.w != 0) && labels[n] != NONE && labels[n] != *l {
                pairs.push((labels[n].min(*l), labels[n].max(*l)));
            }
        }
    }
    pairs.sort_unstable();
    let mut out: Vec<(u32, u32, u32)> = Vec::new();
    for (a, b) in pairs {
        match out.last_mut() {
            Some(last) if (last.0, last.1) == (a, b) => last.2 += 1,
            _ => out.push((a, b, 1)),
        }
    }
    (out, edge)
}

/// A seam or a shadow does not make two things of one.
fn join_alike(field: &Field, labels: &mut [u32], cores: &[u32]) {
    let mut sum = vec![[0f64; 4]; labels.len()];
    for (i, l) in cores.iter().enumerate().filter(|(_, l)| **l != NONE) {
        for (sum, c) in sum[*l as usize].iter_mut().zip(field.colors.all[i].iter().chain(&[1.0])) {
            *sum += f64::from(*c);
        }
    }
    loop {
        let (pairs, edge) = borders(field, labels);
        let mut close: Vec<(f32, u32, u32)> = pairs
            .iter()
            .filter(|(a, b, touch)| f64::from(*touch) > 0.12 * f64::from(edge[*a as usize].min(edge[*b as usize])))
            .map(|(a, b, _)| {
                let [p, q] = [a, b].map(|l| {
                    let s = sum[*l as usize];
                    lab([0, 1, 2].map(|i| (s[i] / s[3]) as f32))
                });
                let d = [0, 1, 2].map(|i| p[i] - q[i]);
                (((d[0] * 0.45).powi(2) + d[1].powi(2) + d[2].powi(2)).sqrt(), *a, *b)
            })
            .filter(|(far, ..)| *far < ALIKE)
            .collect();
        if close.is_empty() {
            return;
        }
        close.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The closest ones first; each one once, because it has another color then
        let mut to: Vec<u32> = (0..labels.len() as u32).collect();
        let mut used = HashSet::new();
        for (_, a, b) in close {
            if used.contains(&a) || used.contains(&b) {
                continue;
            }
            used.extend([a, b]);
            to[b as usize] = a;
            let other = sum[b as usize];
            sum[a as usize].iter_mut().zip(other).for_each(|(s, o)| *s += o);
        }
        labels.iter_mut().filter(|l| **l != NONE).for_each(|l| *l = to[*l as usize]);
    }
}

fn join_small(field: &Field, labels: &mut [u32]) {
    let mut size = vec![0usize; labels.len()];
    labels.iter().filter(|l| **l != NONE).for_each(|l| size[*l as usize] += 1);
    let (mut pairs, _) = borders(field, labels);
    // The longest border counts
    pairs.sort_by_key(|p| p.2);
    let mut to: Vec<u32> = (0..labels.len() as u32).collect();
    for (a, b, _) in pairs {
        for (small, large) in [(a, b), (b, a)] {
            if size[small as usize] < SMALLEST && size[large as usize] >= SMALLEST {
                to[small as usize] = large;
            }
        }
    }
    labels.iter_mut().filter(|l| **l != NONE).for_each(|l| *l = to[*l as usize]);
}
