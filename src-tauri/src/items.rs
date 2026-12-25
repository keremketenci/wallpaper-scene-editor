//! Things that can be added to a character, such as a cigarette. Each is one transparent picture
//! that is made for all characters; a version only stores where it goes.

use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};

use crate::mask;
use crate::problem::Result;

pub const CIGARETTE: &str = "cigarette";

/// An item of a version, in pixels of its finished picture (y points down).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// Name of the picture. Unknown ones, from a newer program, are kept but not shown.
    pub kind: String,
    /// Where it starts; for a cigarette the end in the mouth.
    pub x: f64,
    pub y: f64,
    /// From the start to the other end.
    pub length: f64,
    /// Degrees, clockwise. 0 points to the right.
    pub angle: f64,
    /// 1 = as drawn. Things that point to the viewer look shorter, but not thinner.
    pub thickness: f64,
    /// Shown, until that is changed in Wallpaper Engine. In older versions of this program they never were.
    #[serde(default)]
    pub on: bool,
}

/// The picture of an item, lying from left to right.
pub struct Sprite {
    pub png: &'static [u8],
    pub size: [f64; 2],
    start: [f64; 2],
    end: [f64; 2],
}

/// Keep in step with `src/lib/items.ts`. The pictures are made from the .svg files next to them.
pub fn sprite(kind: &str) -> Option<Sprite> {
    match kind {
        CIGARETTE => Some(Sprite {
            png: include_bytes!("items/cigarette.png"),
            size: [1240.0, 148.0],
            start: [20.0, 74.0],
            end: [1220.0, 74.0],
        }),
        _ => None,
    }
}

impl Item {
    /// Size of one pixel of its picture, along and across.
    pub fn scale(&self, s: &Sprite) -> [f64; 2] {
        let along = self.length / (s.end[0] - s.start[0]);
        [along, along * self.thickness]
    }
    /// A point of its picture in the picture of the character.
    fn at(&self, s: &Sprite, [x, y]: [f64; 2]) -> [f64; 2] {
        let [along, across] = self.scale(s);
        let (x, y) = ((x - s.start[0]) * along, (y - s.start[1]) * across);
        let (sin, cos) = self.angle.to_radians().sin_cos();
        [self.x + x * cos - y * sin, self.y + x * sin + y * cos]
    }
    pub fn middle(&self, s: &Sprite) -> [f64; 2] {
        self.at(s, s.size.map(|n| n / 2.0))
    }
    /// The other end, for a cigarette the burning tip.
    pub fn tip(&self, s: &Sprite) -> [f64; 2] {
        self.at(s, s.end)
    }
    fn corners(&self, s: &Sprite) -> [[f64; 2]; 4] {
        let [w, h] = s.size;
        [[0.0, 0.0], [w, 0.0], [0.0, h], [w, h]].map(|p| self.at(s, p))
    }
}

/// The picture with the items that are shown at first. If they reach over the edge, it gets the same border on all sides, so
/// its middle stays the middle.
pub fn draw(picture: RgbaImage, items: &[Item]) -> Result<RgbaImage> {
    let items: Vec<_> = items.iter().filter(|i| i.on).filter_map(|i| Some((i, sprite(&i.kind)?))).collect();
    let (w, h) = (f64::from(picture.width()), f64::from(picture.height()));
    let over = items.iter().flat_map(|(i, s)| i.corners(s)).flat_map(|[x, y]| [-x, -y, x - w, y - h]);
    // Not endlessly, whatever is written in the file
    let border = over.fold(0.0, f64::max).ceil().min(w.max(h)) as u32;
    let mut out = picture;
    if border > 0 {
        let mut larger = RgbaImage::new(out.width() + 2 * border, out.height() + 2 * border);
        image::imageops::replace(&mut larger, &out, border.into(), border.into());
        out = larger;
    }
    for (item, s) in items {
        put(&mut out, item, &s, f64::from(border))?;
    }
    Ok(out)
}

fn put(picture: &mut RgbaImage, item: &Item, s: &Sprite, border: f64) -> Result<()> {
    let sprite = image::load_from_memory(s.png)?.into_rgba8();
    let [along, across] = item.scale(s);
    let size = [s.size[0] * along, s.size[1] * across].map(|n| n.round().clamp(1.0, 8000.0));
    let sprite = mask::lanczos_rgba(&sprite, [0.0, 0.0, s.size[0], s.size[1]], (size[0] as u32, size[1] as u32));
    let (sin, cos) = item.angle.to_radians().sin_cos();
    let middle = item.middle(s).map(|n| n + border);
    let corners = item.corners(s);
    let range = |axis: usize, end: u32| {
        let low = corners.iter().map(|c| c[axis]).fold(f64::MAX, f64::min) + border;
        let high = corners.iter().map(|c| c[axis]).fold(f64::MIN, f64::max) + border;
        (low - 1.0).clamp(0.0, end.into()) as u32..(high + 2.0).clamp(0.0, end.into()) as u32
    };
    for y in range(1, picture.height()) {
        for x in range(0, picture.width()) {
            let (dx, dy) = (f64::from(x) + 0.5 - middle[0], f64::from(y) + 0.5 - middle[1]);
            let at = [dx * cos + dy * sin + size[0] / 2.0 - 0.5, dy * cos - dx * sin + size[1] / 2.0 - 0.5];
            let over = sample(&sprite, at);
            let under = picture.get_pixel_mut(x, y);
            let (a, b) = (over[3], f64::from(under[3]) / 255.0 * (1.0 - over[3]));
            if a > 0.0 {
                let color = |c: usize| ((over[c] + f64::from(under[c]) * b) / (a + b)).round() as u8;
                *under = Rgba([color(0), color(1), color(2), ((a + b) * 255.0).round() as u8]);
            }
        }
    }
    Ok(())
}

/// Color between four pixels, multiplied with its strength (0 to 1), which is the last value.
fn sample(im: &RgbaImage, [x, y]: [f64; 2]) -> [f64; 4] {
    let mut out = [0.0; 4];
    for (px, wx) in [(x.floor(), 1.0 - x.fract().rem_euclid(1.0)), (x.floor() + 1.0, x.fract().rem_euclid(1.0))] {
        for (py, wy) in [(y.floor(), 1.0 - y.fract().rem_euclid(1.0)), (y.floor() + 1.0, y.fract().rem_euclid(1.0))] {
            if px < 0.0 || py < 0.0 || px >= f64::from(im.width()) || py >= f64::from(im.height()) {
                continue;
            }
            let p = im.get_pixel(px as u32, py as u32);
            let a = f64::from(p[3]) / 255.0 * wx * wy;
            for c in 0..3 {
                out[c] += f64::from(p[c]) * a;
            }
            out[3] += a;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_are_drawn_where_they_are() {
        let empty = RgbaImage::new(300, 200);
        let mut item = Item { kind: CIGARETTE.into(), x: 50.0, y: 100.0, length: 120.0, angle: 90.0, thickness: 2.0, on: true };
        let s = sprite(CIGARETTE).unwrap();
        let picture = image::load_from_memory(s.png).unwrap();
        assert_eq!([f64::from(picture.width()), f64::from(picture.height())], s.size);
        let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.01;
        assert!(near(item.tip(&s), [50.0, 220.0]) && near(item.middle(&s), [50.0, 160.0]));

        // Reaches over the lower edge: the same border everywhere
        let drawn = draw(empty.clone(), std::slice::from_ref(&item)).unwrap();
        let border = (drawn.width() - 300) / 2;
        assert!(border >= 20 && drawn.height() == 200 + 2 * border);
        let solid = |im: &RgbaImage, x: u32, y: u32| im.get_pixel(x, y)[3] > 250;
        assert!(solid(&drawn, 50 + border, 160 + border) && !solid(&drawn, 80 + border, 160 + border));

        item.angle = 0.0;
        let drawn = draw(empty.clone(), std::slice::from_ref(&item)).unwrap();
        assert_eq!(drawn.dimensions(), (300, 200));
        assert!(solid(&drawn, 110, 100) && solid(&drawn, 110, 109) && !solid(&drawn, 110, 115));
        // White paper in the middle, as in the picture
        assert!(drawn.get_pixel(110, 97).0[..3].iter().all(|c| *c > 225));

        item.on = false;
        assert_eq!(draw(empty.clone(), std::slice::from_ref(&item)).unwrap(), empty);
        item.on = true;
        item.kind = "from a newer program".into();
        assert_eq!(draw(empty.clone(), &[item]).unwrap(), empty);
    }
}
