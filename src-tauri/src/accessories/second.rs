//! The second picture: another version of the pose, or a file from the AI.

use std::path::Path;

use image::{DynamicImage, RgbaImage};

use super::{Compared, compare};
use crate::cutout::{self, Background, Kind};
use crate::enlarger;
use crate::motion::Alignment;
use crate::problem::{Problem, Result};
use crate::project::{Project, Version};

/// Up to here a picture is sharp enough as it is.
const SMALL: f64 = 1.2;

impl Project {
    /// Compares a version with another one of the same pose.
    pub fn compare_versions(&self, key: &str, other: &str) -> Result<Compared> {
        let (v, other) = (self.version(key)?, self.version(other)?);
        let (picture, second) = (cutout::open(&v.picture())?, cutout::open(&other.picture())?);
        let ways = ways(&v, &picture, &other, &second);
        Ok(compare(picture, &second, &ways, None))
    }

    /// Compares a version with a picture that the AI changed. The bool is false if it is small and
    /// Real-ESRGAN is not there to make it sharp.
    pub fn compare_file(&self, key: &str, path: &Path) -> Result<(Compared, bool)> {
        let v = self.version(key)?;
        let picture = cutout::open(&v.picture())?;
        let (source, background) = cutout::behind(cutout::open(path)?, None);
        let Finished { picture: second, crop, factor, sharp, dark } = finished(&source, background)?;
        let size = [source.width(), source.height()];
        let mut ways: Vec<_> = Alignment::new(&v.info, size, crop, factor).into_iter().collect();
        ways.extend(Alignment::of_shapes(&picture, &second));
        // The AI got the finished picture, not the first one
        let k = f64::from(size[1]) / f64::from(picture.height());
        if (f64::from(size[0]) / f64::from(picture.width()) / k - 1.0).abs() < 0.02 {
            ways.push(Alignment { scale: k * factor, offset: [0, 1].map(|i| -crop[i] as f64 * factor) });
        }
        Ok((compare(picture, &second, &ways, dark), sharp))
    }
}

/// Where the picture of a version could be on the one of another version.
pub(super) fn ways(v: &Version, picture: &RgbaImage, other: &Version, second: &RgbaImage) -> Vec<Alignment> {
    let same = || {
        let (source, crop) = (other.info.source_size?, other.info.crop?);
        let factor = f64::from(other.info.size[0]) / (crop[2] - crop[0]) as f64;
        Alignment::new(&v.info, source, crop, factor)
    };
    same().into_iter().chain(Alignment::of_shapes(picture, second)).collect()
}

struct Finished {
    picture: RgbaImage,
    /// The part of the file that was used, and how many times larger it got.
    crop: [i64; 4],
    factor: f64,
    sharp: bool,
    /// Its background, if that is still there.
    dark: Option<[u8; 3]>,
}

/// Cut out like a new version, with the usual settings.
fn finished(source: &RgbaImage, background: Background) -> Result<Finished> {
    let limit = background.default_limit();
    let size = cutout::guess_size(source, &background);
    let whole = [0, 0, i64::from(source.width()), i64::from(source.height())];
    let crop = if background.kind == Kind::Busy { whole } else { cutout::find_crop(source, &background, size, limit)? };
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("enlarged.png");
    let mut sharp = true;
    let plain = if cutout::factor(crop) <= SMALL || cutout::large_enough(source, crop) {
        cutout::without_alpha(source)
    } else {
        sharp = enlarger::ready() && cutout::enlarge(source, &path).is_ok();
        if !sharp {
            cutout::enlarge_softly(source, &path)?;
        }
        DynamicImage::from(cutout::open(&path)?).into_rgb8()
    };
    let part = cutout::crop_enlarged(&plain, source.width(), crop);
    // Black lines around a character are a part of a black background
    let color = background.color;
    let dark = (background.kind == Kind::Flat && color.iter().all(|n| *n < 50)).then_some(color);
    let picture = match background.kind {
        _ if dark.is_some() => DynamicImage::from(part.plain).into_rgba8(),
        Kind::Busy => DynamicImage::from(part.plain).into_rgba8(),
        _ => cutout::join(&part.plain, &cutout::cut(source, &background, &part, limit, true)?),
    };
    if picture.width() < 2 {
        return Err(Problem::new("nothingLeft", ""));
    }
    Ok(Finished { picture, crop, factor: part.factor, sharp, dark })
}
