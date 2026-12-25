//! Changing what belongs to an accessory after it was added: what was painted, and with which second picture.

use std::fs;
use std::path::PathBuf;

use image::{GrayImage, Luma, RgbaImage, imageops};
use serde::{Deserialize, Serialize};

use super::{Accessory, Compared, Cut, How, Paint, Patch};
use crate::cutout;
use crate::mask;
use crate::problem::{At, Problem, Result};
use crate::project::{Project, Version};

/// The second picture that was used.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// Only the version itself.
    Nothing,
    /// The number of another version. It may have another name by now.
    Version(u64),
    /// A file, which is kept as it was moved onto the version.
    File,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Made {
    pub how: How,
    pub second: Source,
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
    /// Without a second picture if that is not known anymore.
    pub compared: Option<(Compared, Source)>,
    /// What was painted, white.
    pub chosen: GrayImage,
    pub how: How,
}

/// Up to here two parts of a picture show the same, from 0 to 255 on average.
const SAME: f64 = 7.0;

impl Version {
    /// What was painted, and the second picture if that was a file.
    pub(super) fn redo_files(&self, id: u32) -> [PathBuf; 2] {
        ["chosen", "second"].map(|what| self.folder.join("accessories").join(format!("{id}_{what}.png")))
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
        if let (Some(made), Some(chosen)) = (&a.made, painted.filter(|p| p.dimensions() == picture.dimensions())) {
            let compared = self.compared_with(&v, &picture, id, &made.second)?.map(|c| (c, made.second.clone()));
            return Ok(Reopened { compared, chosen, how: made.how.clone() });
        }

        // From an older version of this program: what is there says what was painted
        let [with, without] = [false, true].map(|bare| cutout::open(&v.accessory_file(id, bare)).map(Patch));
        let with = with?;
        let (part, channel) = match (&without, a.fixed) {
            (_, true) => (&with, 1),
            (Ok(without), _) => (without, 0),
            _ => (&with, 0),
        };
        let [left, top, w, h] = a.area;
        let there = GrayImage::from_fn(w, h, |x, y| {
            Luma([if x + w < part.0.width() && y < part.0.height() && part.0.get_pixel(x + w, y)[channel] > 127 { 255 } else { 0 }])
        });
        let mut chosen = GrayImage::new(picture.width(), picture.height());
        imageops::replace(&mut chosen, &there, left.into(), top.into());
        // It was cut out a little larger, and gold is looked for around what was found
        let chosen = if a.fixed { mask::grow(&chosen, 9) } else { mask::shrink(&chosen, 7) };
        let how = How { drawn: a.drawn || a.fixed, removable: !a.fixed, colored: a.paint.is_some(), gold: true, ways: Vec::new() };
        if a.fixed || how.colored && a.drawn {
            return Ok(Reopened { compared: Some((Compared::alone(picture), Source::Nothing)), chosen, how });
        }
        // The second picture is the one that gives the same again
        let mut sources: Vec<Source> = if a.drawn { vec![Source::Nothing] } else { Vec::new() };
        let pose = |key: &str| key.rsplit_once('/').map(|(pose, _)| pose.to_owned());
        let others = self.versions()?.into_iter().filter(|o| o.info.id != v.info.id && pose(&o.key) == pose(&v.key));
        sources.extend(others.map(|o| Source::Version(o.info.id)));
        let old = without.as_ref().unwrap_or(&with);
        let mut best: Option<(f64, Compared, Source)> = None;
        for source in sources {
            let Some(compared) = self.compared_with(&v, &picture, id, &source)? else { continue };
            let Some(cut) = compared.cut(&chosen, &How::removable(a.drawn)) else { continue };
            let far = unlike(old, a.area, cut.without.as_ref().unwrap_or(&cut.with), cut.area);
            if far < best.as_ref().map_or(SAME, |b| b.0) {
                best = Some((far, compared, source));
            }
        }
        Ok(Reopened { compared: best.map(|(_, compared, source)| (compared, source)), chosen, how })
    }

    fn compared_with(&self, v: &Version, picture: &RgbaImage, id: u32, second: &Source) -> Result<Option<Compared>> {
        Ok(match second {
            Source::Nothing => Some(Compared::alone(picture.clone())),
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
    /// Wallpaper Engine; so do its place, its size and the color it was given.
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
            let paint = cut.own.map(|own| match old.paint {
                Some(paint) if paint.color != paint.own => Paint { own, color: paint.color },
                _ => Paint::plain(own),
            });
            let new = Accessory {
                name: name.to_owned(), on, area: cut.area, moved, drawn: cut.without.is_some(), fixed: cut.fixed, paint,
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

fn find(v: &Version, id: u32) -> Result<&Accessory> {
    v.info.accessories.iter().find(|a| a.id == id).ok_or_else(|| Problem::new("gone", format!("{id}")))
}
