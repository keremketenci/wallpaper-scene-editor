//! The same accessory or cigarette on another version of the pose, so that nobody has to paint or place it again.

use image::RgbaImage;

use super::redo::find;
use super::second::ways;
use super::{Accessory, Compared, Made, Painted, Source, differences, field};
use crate::cutout;
use crate::items::{CIGARETTE, Item};
use crate::motion::redrawn;
use crate::problem::{Problem, Result};
use crate::project::{Project, Version};

const BACK: [u8; 3] = [110; 3];
/// From here on a color says whether something is worn, from 0 to 255.
const CLEAR: f64 = 25.0;

/// Whether a picture shows what is worn, where that can be told from the skin. `None` if it cannot be told.
fn shows(picture: &RgbaImage, with: &RgbaImage, without: &RgbaImage, chosen: &image::GrayImage) -> Option<bool> {
    let color = |im: &RgbaImage, x: u32, y: u32| {
        let c = im.get_pixel(x, y).0.map(f64::from);
        [0, 1, 2].map(|i| (c[i] * c[3] + f64::from(BACK[i]) * (255.0 - c[3])) / 255.0)
    };
    let far = |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| (a[i] - b[i]).abs()).sum::<f64>() / 3.0;
    let (mut like_with, mut like_without) = (0.0, 0.0);
    let mut count = 0;
    for (x, y, _) in chosen.enumerate_pixels().filter(|(_, _, p)| p[0] > 127) {
        let (a, b) = (color(with, x, y), color(without, x, y));
        if far(a, b) > CLEAR {
            let now = color(picture, x, y);
            like_with += far(now, a);
            like_without += far(now, b);
            count += 1;
        }
    }
    (count > 0).then_some(like_with < like_without)
}

impl Project {
    /// Puts the cigarette into the mouth of another version, as long and turned as on the first one. If that has one,
    /// it stays on or off by default. False if its picture was drawn with a cigarette.
    pub(crate) fn copy_cigarette(&self, from: &Version, v: &Version) -> Result<bool> {
        let Some(item) = self.items_of(from)?.into_iter().find(|i| i.kind == CIGARETTE) else { return Ok(false) };
        if v.part_of_picture() {
            return Ok(false);
        }
        // Without what covers the face
        let (here, there) = (from.uncovered()?, v.uncovered()?);
        let field = field(&here, &there, &ways(from, &here, v, &there), BACK);
        let [x, y] = field.apply([item.x, item.y]);
        let mut items = self.items_of(v)?;
        let on = if v.smokes() { items.iter().any(|i| i.kind == CIGARETTE && i.on) } else { item.on };
        items.retain(|i| i.kind != CIGARETTE);
        items.insert(0, Item { x, y, length: item.length * field.way.scale, on, ..item });
        self.put_others(&v.key, items, false)?;
        self.set_smoke_opacity(&v.key, self.smoke_opacity(from)?)?;
        Ok(true)
    }

    /// Puts an accessory of one version on another one, on the same spot of its picture. If that picture was
    /// drawn with it, it can be taken off there. One with the same name is replaced; it keeps its number and whether
    /// it is on by default. False if its spot was not found.
    pub(crate) fn copy_accessory(&self, from: &Version, id: u32, v: &Version) -> Result<bool> {
        let a = find(from, id)?;
        if a.fixed || a.paint.is_some() {
            return Err(Problem::new("gone", &a.name));
        }
        let drawn_as = cutout::open(&from.picture())?;
        let picture = cutout::open(&v.picture())?;
        let field = field(&picture, &drawn_as, &ways(v, &picture, from, &drawn_as), BACK);
        let (painted, exact) = from.painted(a)?;
        let chosen = redrawn(&painted, picture.dimensions(), |p| field.apply(p));

        // Only this one is worn: the others would be differences, too
        let bare = from.bare(drawn_as)?;
        let mut worn = bare.clone();
        from.accessory(id)?.put(&mut worn, a.area.map(f64::from), None);
        let [with, without] = [&worn, &bare].map(|im| field.redraw(picture.dimensions(), im));
        let Some(drawn) = shows(&picture, &with, &without, &chosen) else { return Ok(false) };
        let second = if drawn { without } else { with };
        let parts = differences(&picture, &second, BACK);
        let compared = Compared::of(picture, second, parts);
        let chosen = if exact { chosen } else { compared.widened(&chosen, drawn) };
        let Some(cut) = compared.cut(&chosen, drawn) else { return Ok(false) };
        let painted = Painted { cut: &cut, compared: &compared, chosen: &chosen, made: Made { second: Source::File, exact: true } };

        let name = a.name.trim();
        let same = |b: &&Accessory| !b.fixed && b.paint.is_none() && b.name.trim().to_lowercase() == name.to_lowercase();
        let new = match v.info.accessories.iter().find(same) {
            Some(old) => {
                self.change_accessory(&v.key, old.id, &old.name, old.on, &painted)?;
                old.id
            }
            // Without it the version would look different than before
            None => self.add_painted(&v.key, name, a.on || drawn, &painted)?,
        };
        if drawn {
            return Ok(true);
        }
        // It may have been put somewhere else
        let mut all = self.version(&v.key)?.info.accessories;
        if let Some(b) = all.iter_mut().find(|b| b.id == new) {
            let moved = a.moved.map(|n| n / field.way.scale);
            if (b.moved, b.scale) != (moved, a.scale) {
                (b.moved, b.scale) = (moved, a.scale);
                self.set_accessories(&v.key, all)?;
            }
        }
        Ok(true)
    }
}
