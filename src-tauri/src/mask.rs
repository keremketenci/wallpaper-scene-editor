//! Black and white masks (0 or 255 per pixel) and the resizing used for them.

use std::collections::VecDeque;

use fast_image_resize::{
    FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer, images::Image, images::ImageRef,
};
use image::{GrayImage, RgbImage, RgbaImage};
use rayon::prelude::*;

/// Resizes the part `area` (x, y, width, height) of raw pixels to `to`.
fn resize_raw(
    data: &[u8], from: (u32, u32), pixel: PixelType, area: [f64; 4], to: (u32, u32), filter: FilterType,
) -> Vec<u8> {
    // Very narrow pictures would become nothing
    let to = (to.0.max(1), to.1.max(1));
    let src = ImageRef::new(from.0, from.1, data, pixel).expect("buffer fits the size");
    let mut dst = Image::new(to.0, to.1, pixel);
    let options = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(filter))
        .crop(area[0], area[1], area[2], area[3]);
    Resizer::new().resize(&src, &mut dst, &options).expect("sizes are valid");
    dst.into_vec()
}

fn whole(size: (u32, u32)) -> [f64; 4] {
    [0.0, 0.0, size.0 as f64, size.1 as f64]
}

/// Smooth resize of a part of a picture.
pub fn lanczos_rgb(im: &RgbImage, area: [f64; 4], to: (u32, u32)) -> RgbImage {
    let v = resize_raw(im, im.dimensions(), PixelType::U8x3, area, to, FilterType::Lanczos3);
    RgbImage::from_raw(to.0, to.1, v).expect("size matches")
}

/// Transparent pixels do not color the edges.
pub fn lanczos_rgba(im: &RgbaImage, area: [f64; 4], to: (u32, u32)) -> RgbaImage {
    let v = resize_raw(im, im.dimensions(), PixelType::U8x4, area, to, FilterType::Lanczos3);
    RgbaImage::from_raw(to.0, to.1, v).expect("size matches")
}

pub fn lanczos_gray(im: &GrayImage, area: [f64; 4], to: (u32, u32)) -> GrayImage {
    let v = resize_raw(im, im.dimensions(), PixelType::U8, area, to, FilterType::Lanczos3);
    GrayImage::from_raw(to.0, to.1, v).expect("size matches")
}

/// Average of the covered pixels, for making things smaller.
pub fn average_rgb(im: &RgbImage, to: (u32, u32)) -> RgbImage {
    let v = resize_raw(im, im.dimensions(), PixelType::U8x3, whole(im.dimensions()), to, FilterType::Box);
    RgbImage::from_raw(to.0, to.1, v).expect("size matches")
}

pub fn average_gray(im: &GrayImage, to: (u32, u32)) -> GrayImage {
    let to = (to.0.max(1), to.1.max(1));
    let v = resize_raw(im, im.dimensions(), PixelType::U8, whole(im.dimensions()), to, FilterType::Box);
    GrayImage::from_raw(to.0, to.1, v).expect("size matches")
}

/// Builds a mask from the color of every pixel.
pub fn select(im: &RgbImage, test: impl Fn(u8, u8, u8) -> bool + Sync) -> GrayImage {
    let mut out = GrayImage::new(im.width(), im.height());
    let w = im.width() as usize;
    out.par_chunks_mut(w).zip(im.par_chunks(w * 3)).for_each(|(o, i)| {
        for (o, [r, g, b]) in o.iter_mut().zip(i.as_chunks::<3>().0) {
            *o = if test(*r, *g, *b) { 255 } else { 0 };
        }
    });
    out
}

pub fn above(m: &GrayImage, limit: u8) -> GrayImage {
    map(m, |v| if v > limit { 255 } else { 0 })
}

pub fn map(m: &GrayImage, f: impl Fn(u8) -> u8 + Sync) -> GrayImage {
    let mut out = m.clone();
    out.par_iter_mut().for_each(|v| *v = f(*v));
    out
}

pub fn invert(m: &GrayImage) -> GrayImage {
    map(m, |v| 255 - v)
}

fn join(a: &GrayImage, b: &GrayImage, f: impl Fn(u8, u8) -> u8 + Sync) -> GrayImage {
    let mut out = a.clone();
    out.par_iter_mut().zip(b.par_iter()).for_each(|(a, b)| *a = f(*a, *b));
    out
}

pub fn either(a: &GrayImage, b: &GrayImage) -> GrayImage {
    join(a, b, u8::max)
}

pub fn both(a: &GrayImage, b: &GrayImage) -> GrayImage {
    join(a, b, |a, b| ((a as u32 * b as u32 + 127) / 255) as u8)
}

/// White pixels in the square around each pixel, compared with `least`. Borders repeat.
fn count(m: &GrayImage, size: u32, least: u32) -> GrayImage {
    let (w, h, r) = (m.width() as usize, m.height() as usize, size as isize / 2);
    let near = |i: usize, d: isize, n: usize| (i as isize + d).clamp(0, n as isize - 1) as usize;
    let mut rows = vec![0u8; w * h];
    rows.par_chunks_mut(w).zip(m.par_chunks(w)).for_each(|(o, i)| {
        for x in 0..w {
            o[x] = (-r..=r).map(|d| i[near(x, d, w)] >> 7).sum();
        }
    });
    let mut out = GrayImage::new(m.width(), m.height());
    out.par_chunks_mut(w).enumerate().for_each(|(y, o)| {
        for (x, o) in o.iter_mut().enumerate() {
            let n: u32 = (-r..=r).map(|d| rows[near(y, d, h) * w + x] as u32).sum();
            *o = if n >= least { 255 } else { 0 };
        }
    });
    out
}

/// Removes specks and pinholes.
pub fn median(m: &GrayImage, size: u32) -> GrayImage {
    count(m, size, size * size / 2 + 1)
}

pub fn grow(m: &GrayImage, size: u32) -> GrayImage {
    count(m, size, 1)
}

pub fn shrink(m: &GrayImage, size: u32) -> GrayImage {
    count(m, size, size * size)
}

/// Enlarges a small mask back to full size without smoothing.
pub fn enlarge(m: &GrayImage, to: (u32, u32)) -> GrayImage {
    let at = |i: u32, n: u32, small: u32| (((i as f64 + 0.5) * small as f64 / n as f64) as u32).min(small - 1);
    let columns: Vec<usize> = (0..to.0).map(|x| at(x, to.0, m.width()) as usize).collect();
    let mut out = GrayImage::new(to.0, to.1);
    let w = m.width() as usize;
    out.par_chunks_mut(to.0 as usize).enumerate().for_each(|(y, o)| {
        let row = &m.as_raw()[at(y as u32, to.1, m.height()) as usize * w..][..w];
        for (o, &x) in o.iter_mut().zip(&columns) {
            *o = row[x];
        }
    });
    out
}

/// Slightly soft edges: a blur that reaches three pixels.
pub fn soften(m: &GrayImage, radius: f64) -> GrayImage {
    // Three passes of a very narrow box blur, close to a Gaussian blur of this radius
    let s = radius * radius / 3.0;
    let l = (((12.0 * s + 1.0).sqrt() - 1.0) / 2.0).floor();
    assert!(l == 0.0, "only for small radii");
    let a = -3.0 * s / (6.0 * (s - 1.0));
    let one = [a / (1.0 + 2.0 * a), 1.0 / (1.0 + 2.0 * a), a / (1.0 + 2.0 * a)];
    let mut k = vec![1.0];
    for _ in 0..3 {
        let mut next = vec![0.0; k.len() + 2];
        for (i, v) in k.iter().enumerate() {
            for (j, o) in one.iter().enumerate() {
                next[i + j] += v * o;
            }
        }
        k = next;
    }
    let (w, h) = (m.width() as usize, m.height() as usize);
    let near = |i: usize, d: usize, n: usize| (i + d).saturating_sub(3).min(n - 1);
    let mut rows = vec![0f32; w * h];
    rows.par_chunks_mut(w).zip(m.par_chunks(w)).for_each(|(o, i)| {
        for x in 0..w {
            o[x] = k.iter().enumerate().map(|(d, k)| i[near(x, d, w)] as f32 * *k as f32).sum();
        }
    });
    let mut out = GrayImage::new(m.width(), m.height());
    out.par_chunks_mut(w).enumerate().for_each(|(y, o)| {
        for (x, o) in o.iter_mut().enumerate() {
            let v: f32 = k.iter().enumerate().map(|(d, k)| rows[near(y, d, h) * w + x] * *k as f32).sum();
            *o = v.round() as u8;
        }
    });
    out
}

/// Left, top, right, bottom of the white area (right and bottom are just outside of it).
pub fn bounds(m: &GrayImage) -> Option<[i64; 4]> {
    let w = m.width() as usize;
    let mut b: Option<[i64; 4]> = None;
    for (y, row) in m.chunks_exact(w).enumerate() {
        let (Some(x0), Some(x1)) = (row.iter().position(|v| *v > 0), row.iter().rposition(|v| *v > 0)) else {
            continue;
        };
        let (x0, x1, y) = (x0 as i64, x1 as i64 + 1, y as i64);
        b = Some(b.map_or([x0, y, x1, y + 1], |b| [b[0].min(x0), b[1], b[2].max(x1), y + 1]));
    }
    b
}

/// The connected white parts, each as the places of its pixels.
pub fn parts(m: &GrayImage) -> Vec<Vec<usize>> {
    let (w, h) = (m.width() as usize, m.height() as usize);
    let mut seen = vec![false; w * h];
    let mut all = Vec::new();
    for start in 0..w * h {
        if seen[start] || m.as_raw()[start] == 0 {
            continue;
        }
        let (mut part, mut next) = (vec![start], 0);
        seen[start] = true;
        while next < part.len() {
            let i = part[next];
            next += 1;
            let (x, y) = (i % w, i / w);
            let around = [(x > 0, i.wrapping_sub(1)), (x + 1 < w, i + 1), (y > 0, i.wrapping_sub(w)), (y + 1 < h, i + w)];
            for (inside, n) in around {
                if inside && !seen[n] && m.as_raw()[n] > 0 {
                    seen[n] = true;
                    part.push(n);
                }
            }
        }
        all.push(part);
    }
    all
}

/// Keeps the connected white parts for which `keep(area, touches the edge)` is true.
pub fn keep_parts(m: &GrayImage, keep: impl Fn(usize, bool) -> bool) -> GrayImage {
    let (w, h) = (m.width() as usize, m.height() as usize);
    let mut out = GrayImage::new(m.width(), m.height());
    for part in parts(m) {
        let edge = part.iter().any(|i| i % w == 0 || i / w == 0 || i % w == w - 1 || i / w == h - 1);
        if keep(part.len(), edge) {
            part.into_iter().for_each(|i| out.as_mut()[i] = 255);
        }
    }
    out
}

/// Paints the inside of a shape white.
pub fn fill(m: &mut GrayImage, shape: &[[f64; 2]]) {
    let (w, h) = m.dimensions();
    let low = shape.iter().map(|p| p[1]).fold(f64::MAX, f64::min).max(0.0) as u32;
    let high = (shape.iter().map(|p| p[1]).fold(0.0, f64::max).ceil() as u32).min(h);
    for y in low..high {
        let at = f64::from(y) + 0.5;
        let sides = shape.iter().zip(shape.iter().cycle().skip(1));
        let mut crossed: Vec<f64> = sides
            .filter(|(a, b)| (a[1] > at) != (b[1] > at))
            .map(|(a, b)| a[0] + (b[0] - a[0]) * (at - a[1]) / (b[1] - a[1]))
            .collect();
        crossed.sort_by(f64::total_cmp);
        for [from, to] in crossed.as_chunks::<2>().0 {
            for x in (from + 0.5).max(0.0) as u32..((to + 0.5).max(0.0) as u32).min(w) {
                m.put_pixel(x, y, image::Luma([255]));
            }
        }
    }
}

/// Everything in `room` that is connected to `start`, also diagonally.
pub fn spread(start: &GrayImage, room: &GrayImage) -> GrayImage {
    let (w, h) = (room.width() as usize, room.height() as usize);
    let mut out = both(&grow(start, 3), room);
    let mut todo: VecDeque<usize> = (0..w * h).filter(|i| out.as_raw()[*i] > 0).collect();
    while let Some(i) = todo.pop_front() {
        let (x, y) = (i % w, i / w);
        for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
            for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                let n = ny * w + nx;
                if room.as_raw()[n] > 0 && out.as_raw()[n] == 0 {
                    out.as_mut()[n] = 255;
                    todo.push_back(n);
                }
            }
        }
    }
    out
}

pub fn white(m: &GrayImage) -> usize {
    m.par_iter().filter(|v| **v == 255).count()
}
