//! Changing what belongs to an accessory after it was added: what was painted, and with which second picture.

use std::fs;
use std::path::PathBuf;

use image::{GrayImage, Luma, RgbaImage, imageops};
use serde::{Deserialize, Serialize};

use super::{Accessory, Compared, Cut, Patch};
use crate::cutout;
use crate::mask;
use crate::problem::{At, Problem, Result};
use crate::project::{Project, Version};

/// The second picture that was used.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// Only the version itself. Older versions of this program could do that.
    Nothing,
    /// The number of another version. It may have another name by now.
    Version(u64),
    /// A file, which is kept as it was moved onto the version.
    File,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Made {
    pub second: Source,
    /// Only what was painted was cut out. Older versions of this program took some of what is around it as well.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exact: bool,
}

/// What was cut out, and from what.
pub struct Painted<'a> {
    pub cut: &'a Cut,
    pub compared: &'a Compared,
    /// White where it was painted.
    pub chosen: &'a GrayImage,
    pub made: Made,
}

/// An accessory that is changed again.
pub struct Reopened {
    pub compared: Compared,
    pub second: Source,
    /// The second picture is not known anymore. It was made of what was cut out, so it shows nothing more.
    pub missing: bool,
    /// What was painted, white.
    pub chosen: GrayImage,
    /// The picture of the version shows it.
    pub drawn: bool,
}

/// Up to here two parts of a picture show the same, from 0 to 255 on average.
const SAME: f64 = 7.0;

impl Version {
    /// What was painted, and the second picture if that was a file.
    pub(super) fn redo_files(&self, id: u32) -> [PathBuf; 2] {
        ["chosen", "second"].map(|what| self.folder.join("accessories").join(format!("{id}_{what}.png")))
    }
    /// What was painted, white, and whether only that was cut out.
    pub(super) fn painted(&self, a: &Accessory) -> Result<(GrayImage, bool)> {
        let painted = image::open(&self.redo_files(a.id)[0]).ok().map(image::DynamicImage::into_luma8);
        match painted.filter(|p| p.dimensions() == self.info.size.into()) {
            Some(painted) => Ok((painted, a.made.as_ref().is_some_and(|m| m.exact))),
            None => Ok((self.cut_area(a, &cutout::open(&self.accessory_file(a.id, a.drawn)).map(Patch)?), false)),
        }
    }
    /// About the same, from what was cut out.
    fn cut_area(&self, a: &Accessory, old: &Patch) -> GrayImage {
        let [left, top, w, h] = a.area;
        let there = GrayImage::from_fn(w, h, |x, y| {
            Luma([if x + w < old.0.width() && y < old.0.height() && old.0.get_pixel(x + w, y)[0] > 127 { 255 } else { 0 }])
        });
        let mut chosen = GrayImage::new(self.info.size[0], self.info.size[1]);
        imageops::replace(&mut chosen, &there, left.into(), top.into());
        // It was cut out a little larger
        mask::shrink(&chosen, 7)
    }
}

/// How much the same part of two cuts differs where the first one counts.
fn unlike(a: &Patch, a_at: [u32; 4], b: &Patch, b_at: [u32; 4]) -> f64 {
    let (mut sum, mut count) = (0.0, 0.0);
    for y in 0..a_at[3] {
        for x in 0..a_at[2] {
            if a.0.get_pixel(x + a_at[2], y)[0] < 200 {
                continue;
            }
            count += 1.0;
            let (bx, by) = ((a_at[0] + x).wrapping_sub(b_at[0]), (a_at[1] + y).wrapping_sub(b_at[1]));
            if bx >= b_at[2] || by >= b_at[3] {
                sum += 255.0;
                continue;
            }
            let (p, q) = (a.0.get_pixel(x, y), b.0.get_pixel(bx, by));
            sum += (0..4).map(|i| f64::from(p[i].abs_diff(q[i]))).sum::<f64>() / 4.0;
        }
    }
    if count > 0.0 { sum / count } else { 255.0 }
}

impl Project {
    /// Keeps what is needed to change it again.
    pub(super) fn keep(&self, v: &Version, id: u32, painted: &Painted) -> Result<()> {
        let [chosen, second] = v.redo_files(id);
        painted.chosen.save(&chosen).at(&chosen)?;
        if painted.made.second == Source::File { painted.compared.other.save(&second).at(&second) } else { Ok(()) }
    }

    /// Everything to paint an accessory again.
    pub fn reopen_accessory(&self, key: &str, id: u32) -> Result<Reopened> {
        let v = self.version(key)?;
        let a = find(&v, id)?;
        let picture = cutout::open(&v.picture())?;
        let painted = image::open(&v.redo_files(id)[0]).ok().map(image::DynamicImage::into_luma8);
        let painted = painted.filter(|p| p.dimensions() == picture.dimensions());
        let (chosen, exact, known) = if let (Some(made), Some(chosen)) = (&a.made, painted) {
            (chosen, made.exact, self.compared_with(&v, &picture, id, &made.second)?.map(|c| (c, made.second.clone())))
        } else {
            let (chosen, known) = self.reopen_older(&v, a, &picture)?;
            (chosen, false, known)
        };
        let missing = known.is_none();
        let (compared, second) = match known {
            Some(known) => known,
            None => {
                let other = if a.drawn {
                    v.bare(picture.clone())?
                } else {
                    let mut other = picture.clone();
                    v.accessory(id)?.put(&mut other, a.area.map(f64::from), None);
                    other
                };
                (Compared::aligned(picture, other), Source::File)
            }
        };
        // It shows all that was cut out, so nothing gets lost when it is saved again
        let chosen = if exact { chosen } else { compared.widened(&chosen, a.drawn) };
        Ok(Reopened { compared, second, missing, chosen, drawn: a.drawn })
    }

    /// One from an older version of this program: what is there says what was painted, and the second picture
    /// is the one that gives the same again.
    fn reopen_older(&self, v: &Version, a: &Accessory, picture: &RgbaImage) -> Result<(GrayImage, Option<(Compared, Source)>)> {
        let old = cutout::open(&v.accessory_file(a.id, a.drawn)).map(Patch)?;
        let chosen = v.cut_area(a, &old);
        let pose = |key: &str| key.rsplit_once('/').map(|(pose, _)| pose.to_owned());
        let mut best: Option<(f64, Compared, Source)> = None;
        for other in self.versions()?.into_iter().filter(|o| o.info.id != v.info.id && pose(&o.key) == pose(&v.key)) {
            let source = Source::Version(other.info.id);
            let Some(compared) = self.compared_with(v, picture, a.id, &source)? else { continue };
            let Some(cut) = compared.cut(&compared.widened(&chosen, a.drawn), a.drawn) else { continue };
            let far = unlike(&old, a.area, cut.without.as_ref().unwrap_or(&cut.with), cut.area);
            if far < best.as_ref().map_or(SAME, |b| b.0) {
                best = Some((far, compared, source));
            }
        }
        Ok((chosen, best.map(|(_, compared, source)| (compared, source))))
    }

    fn compared_with(&self, v: &Version, picture: &RgbaImage, id: u32, second: &Source) -> Result<Option<Compared>> {
        Ok(match second {
            Source::Nothing => None,
            Source::Version(number) => {
                let other = self.versions()?.into_iter().find(|o| o.info.id == *number);
                other.map(|o| self.compare_versions(&v.key, &o.key)).transpose()?
            }
            Source::File => {
                let other = cutout::open(&v.redo_files(id)[1]).ok();
                other.filter(|o| o.dimensions() == picture.dimensions()).map(|o| Compared::aligned(picture.clone(), o))
            }
        })
    }

    /// Puts something else in the place of an accessory. Its number stays, and with it what was set in
    /// Wallpaper Engine; so do its place and its size.
    pub fn change_accessory(&self, key: &str, id: u32, name: &str, on: bool, painted: &Painted) -> Result<()> {
        let cut = painted.cut;
        let v = self.version(key)?;
        let old = find(&v, id)?;
        let [chosen, second] = v.redo_files(id);
        let files = [v.accessory_file(id, false), v.accessory_file(id, true), chosen, second];
        let before = files.each_ref().map(|f| fs::read(f).ok());
        let store = || -> Result<()> {
            cut.with.0.save(&files[0]).at(&files[0])?;
            if let Some(without) = &cut.without {
                without.0.save(&files[1]).at(&files[1])?;
            }
            self.keep(&v, id, painted)?;
            // It grows from its middle, which may be somewhere else now
            let middle = |[left, top, w, h]: [u32; 4]| [f64::from(left) + f64::from(w) / 2.0, f64::from(top) + f64::from(h) / 2.0];
            let (from, to) = (middle(old.area), middle(cut.area));
            let moved = [0, 1].map(|i| old.moved[i] + (from[i] - to[i]) * (1.0 - old.scale));
            let new = Accessory {
                name: name.to_owned(), on, area: cut.area, moved, drawn: cut.without.is_some(),
                made: Some(painted.made.clone()), ..old.clone()
            };
            let all = v.info.accessories.iter().map(|a| if a.id == id { new.clone() } else { a.clone() }).collect();
            self.set_accessories(key, all)
        };
        let done = store();
        if done.is_err() {
            for (file, data) in files.iter().zip(before) {
                let _ = match data {
                    Some(data) => fs::write(file, data),
                    None => fs::remove_file(file),
                };
            }
            let _ = self.put_accessories(&v);
        }
        done
    }
}

pub(super) fn find(v: &Version, id: u32) -> Result<&Accessory> {
    v.info.accessories.iter().find(|a| a.id == id).ok_or_else(|| Problem::new("gone", format!("{id}")))
}
