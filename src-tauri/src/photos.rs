//! Photos: still pictures of the screen for the Windows desktop, in `photos/`. Each one carries what
//! it shows in a text of the PNG file, so it can be opened and changed again.

use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use image::RgbImage;
use serde::{Deserialize, Serialize};

use crate::cutout;
use crate::items;
use crate::problem::{At, Problem, Result};
use crate::project::{Place, Project};

/// Name of the text in the PNG file.
const KEYWORD: &str = "Wallpaper Scene Editor";

/// What a photo shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    /// `<character>/<pose>/<version>`
    pub key: String,
    pub place: Place,
    pub color: [u8; 3],
}

/// A file in `photos/`.
#[derive(Debug, Clone)]
pub struct Photo {
    pub name: String,
    /// The version it shows. `None` if it cannot be changed: that version is gone, or this is not one
    /// of the program's photos.
    pub key: Option<String>,
    pub modified: SystemTime,
}

/// What the name of a photo says. Photos from before 1.7.0 have nothing else.
#[derive(Debug, PartialEq)]
struct Name {
    key: String,
    color: [u8; 3],
    /// How far the middle of the character is right of the middle of the screen.
    off: i64,
    y: i64,
    zoom: f64,
}

impl Name {
    /// `center`: how far the middle of the character is right of the middle of its picture.
    fn new(shot: &Shot, center: f64) -> Self {
        let Place { x, y, scale } = shot.place;
        Self {
            key: shot.key.clone(),
            color: shot.color,
            off: (x + center * scale - cutout::SCREEN.0 / 2.0).round() as i64,
            y: y.round() as i64,
            zoom: scale * 100.0,
        }
    }
    /// Such as `alice_sitting_original_7a2038_left120_y540_zoom45.2_1920x1080.png`.
    fn file(&self, [width, height]: [u32; 2]) -> String {
        let [r, g, b] = self.color;
        let side = match self.off {
            0 => "middle".to_owned(),
            off @ 1.. => format!("right{off}"),
            off => format!("left{}", -off),
        };
        let (key, y, zoom) = (self.key.replace('/', "_"), self.y, self.zoom);
        format!("{key}_{r:02x}{g:02x}{b:02x}_{side}_y{y}_zoom{zoom:.1}_{width}x{height}.png")
    }
    fn parse(file: &str) -> Option<Self> {
        let mut parts = file.strip_suffix(".png")?.rsplitn(6, '_');
        let (width, height) = parts.next()?.split_once('x')?;
        (width.parse::<u32>().is_ok() && height.parse::<u32>().is_ok()).then_some(())?;
        let zoom = parts.next()?.strip_prefix("zoom")?.parse().ok()?;
        let y = parts.next()?.strip_prefix('y')?.parse().ok()?;
        let side = parts.next()?;
        let off = match (side.strip_prefix("left"), side.strip_prefix("right")) {
            (Some(n), _) => -n.parse::<i64>().ok()?,
            (_, Some(n)) => n.parse().ok()?,
            _ => (side == "middle").then_some(0)?,
        };
        let color = parts.next().filter(|c| c.len() == 6)?;
        let [_, r, g, b] = u32::from_str_radix(color, 16).ok()?.to_be_bytes();
        // Folder names never contain "_"
        Some(Self { key: parts.next()?.replace('_', "/"), color: [r, g, b], off, y, zoom })
    }
    /// The way back from `new`, as exactly as the rounded numbers allow.
    fn shot(self, center: f64) -> Shot {
        let scale = self.zoom / 100.0;
        let x = cutout::SCREEN.0 / 2.0 + self.off as f64 - center * scale;
        Shot { key: self.key, place: Place { x, y: self.y as f64, scale }, color: self.color }
    }
}

/// Width of a photo and the text in it.
fn read(path: &Path) -> Result<(u32, Option<Shot>)> {
    let file = BufReader::new(File::open(path).at(path)?);
    let reader = png::Decoder::new(file).read_info().at(path)?;
    let info = reader.info();
    let text = info.utf8_text.iter().find(|t| t.keyword == KEYWORD).and_then(|t| t.get_text().ok());
    Ok((info.width, text.and_then(|t| serde_json::from_str(&t).ok())))
}

/// Never leaves a half-written photo.
fn write(path: &Path, photo: &RgbImage, shot: &Shot) -> Result<()> {
    let text = serde_json::to_string(shot)?;
    let new = path.with_extension("png.new");
    let store = || -> Result<()> {
        let mut encoder = png::Encoder::new(BufWriter::new(File::create(&new).at(&new)?), photo.width(), photo.height());
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_filter(png::Filter::Adaptive);
        encoder.add_itxt_chunk(KEYWORD.into(), text).at(&new)?;
        let mut writer = encoder.write_header().at(&new)?;
        writer.write_image_data(photo).at(&new)?;
        writer.finish().at(&new)?;
        fs::rename(&new, path).at(path)
    };
    let done = store();
    if done.is_err() {
        let _ = fs::remove_file(&new);
    }
    done
}

impl Project {
    fn photo_folder(&self) -> PathBuf {
        self.root.join("photos")
    }
    /// The file of a photo. `name` must not lead out of the folder.
    pub fn photo_file(&self, name: &str) -> Result<PathBuf> {
        let plain = Path::new(name).file_name().is_some_and(|n| n == name);
        let path = self.photo_folder().join(name);
        if plain && path.is_file() { Ok(path) } else { Err(Problem::new("gone", name)) }
    }
    /// All photos, the newest first.
    pub fn photos(&self) -> Result<Vec<Photo>> {
        let versions = self.versions()?;
        let mut found = self.all_photos()?;
        for photo in &mut found {
            photo.key.take_if(|key| !versions.iter().any(|v| v.key == *key));
        }
        Ok(found)
    }
    fn photos_of(&self, key: &str) -> Result<Vec<Photo>> {
        let mut found = self.all_photos()?;
        found.retain(|p| p.key.as_deref() == Some(key));
        Ok(found)
    }
    /// Also with versions that are gone.
    fn all_photos(&self) -> Result<Vec<Photo>> {
        let folder = self.photo_folder();
        if !folder.is_dir() {
            return Ok(Vec::new());
        }
        let mut found = Vec::new();
        for entry in fs::read_dir(&folder).at(&folder)? {
            let entry = entry.at(&folder)?;
            let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
            if !path.is_file() || !name.to_lowercase().ends_with(".png") {
                continue;
            }
            let written = read(&path).ok().and_then(|(_, shot)| Some(shot?.key));
            let key = written.or_else(|| Name::parse(&name).map(|n| n.key));
            let modified = entry.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
            found.push(Photo { name, key, modified });
        }
        found.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.name.cmp(&b.name)));
        Ok(found)
    }
    /// After a version got another name: its photos still belong to it. Names that somebody chose stay.
    pub(crate) fn rename_photos(&self, old: &str, new: &str) {
        for photo in self.photos_of(old).unwrap_or_default() {
            let path = self.photo_folder().join(&photo.name);
            if let (Ok((_, Some(shot))), Ok(picture)) = (read(&path), image::open(&path)) {
                let done = write(&path, &picture.into_rgb8(), &Shot { key: new.to_owned(), ..shot });
                if done.is_ok() {
                    // The newest ones are first in the list
                    let _ = File::options().write(true).open(&path).and_then(|f| f.set_modified(photo.modified));
                }
            }
            let end = Name::parse(&photo.name).and_then(|_| photo.name.strip_prefix(&old.replace('/', "_")));
            let to = end.map(|end| self.photo_folder().join(new.replace('/', "_") + end));
            if let Some(to) = to.filter(|to| !to.exists()) {
                let _ = fs::rename(&path, to);
            }
        }
    }

    /// What a photo shows, and its width.
    pub fn photo(&self, name: &str) -> Result<(Shot, u32)> {
        let (width, shot) = read(&self.photo_file(name)?)?;
        if let Some(shot) = shot {
            return Ok((shot, width));
        }
        let name = Name::parse(name).ok_or_else(|| Problem::new("notAPhoto", name))?;
        let alpha = cutout::alpha_of(&self.version(&name.key)?.picture())?;
        Ok((name.shot(cutout::mass_center(&alpha) - f64::from(alpha.width()) / 2.0), width))
    }
    /// Saves one character on a plain color, without clock or other things. `replace` is the photo
    /// that is changed; its name follows the change, unless somebody chose another one. Without it,
    /// only exactly the same choice replaces its old photo.
    pub fn save_photo(&self, shot: &Shot, width: u32, replace: Option<&str>) -> Result<PathBuf> {
        let v = self.version(&shot.key)?;
        let picture = cutout::open(&v.picture())?;
        let center = cutout::mass_center(&cutout::alpha(&picture)) - f64::from(picture.width()) / 2.0;
        let complete = items::draw(v.wearing(picture, |a| a.on)?, &v.info.items)?;
        let photo = cutout::photo(&complete, shot.place, shot.color, width.clamp(640, 7680));
        let folder = self.photo_folder();
        fs::create_dir_all(&folder).at(&folder)?;
        let old = replace.map(|name| self.photo_file(name)).transpose()?;
        let own = replace.filter(|name| Name::parse(name).is_none());
        let name = own.map_or_else(|| Name::new(shot, center).file(photo.dimensions().into()), str::to_owned);
        let path = folder.join(name);
        write(&path, &photo, shot)?;
        if let Some(old) = old.filter(|old| *old != path) {
            fs::remove_file(&old).at(&old)?;
        }
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::NewVersion;
    use crate::templates::Start;
    use image::{GrayImage, Luma, Rgba, RgbaImage};

    fn shot(x: f64, y: f64, scale: f64) -> Shot {
        Shot { key: "alice/sitting/no-hat".into(), place: Place { x, y, scale }, color: [122, 32, 56] }
    }

    #[test]
    fn names_say_what_a_photo_shows() {
        let name = |x, scale| Name::new(&shot(x, 540.4, scale), 50.0).file([1920, 1080]);
        // 50 * 0.4 = 20 to the right
        assert_eq!(name(940.0, 0.4), "alice_sitting_no-hat_7a2038_middle_y540_zoom40.0_1920x1080.png");
        assert_eq!(name(820.0, 0.4), "alice_sitting_no-hat_7a2038_left120_y540_zoom40.0_1920x1080.png");
        assert_eq!(name(960.0, 0.452), "alice_sitting_no-hat_7a2038_right23_y540_zoom45.2_1920x1080.png");

        for (x, y, scale) in [(940.0, 540.0, 0.4), (820.0, -12.0, 0.4), (1100.0, 540.0, 0.5)] {
            let there = shot(x, y, scale);
            let back = Name::parse(&Name::new(&there, 50.0).file([1920, 1080])).unwrap().shot(50.0);
            assert_eq!((&back.key, back.color, back.place.y), (&there.key, there.color, y));
            assert!((back.place.x - x).abs() < 1e-9 && (back.place.scale - scale).abs() < 1e-9);
        }
        for other in ["desktop.png", "a_b_c_7a2038_middle_y5_zoom4_big.png", "a_b_c_red_middle_y5_zoom4.0_1x1.png"] {
            assert_eq!(Name::parse(other), None, "{other}");
        }
    }

    #[test]
    fn photos_can_be_opened_and_changed() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::Empty, None).unwrap();
        let p = Project::open(&root).unwrap();
        assert!(p.photos().unwrap().is_empty());
        let source = top.path().join("picture.png");
        RgbaImage::from_pixel(100, 200, Rgba([200, 100, 50, 255])).save(&source).unwrap();
        // The character is only in the right half of its picture, so its middle is 25 to the right
        let alpha = GrayImage::from_fn(100, 200, |x, _| Luma([if x < 50 { 0 } else { 255 }]));
        p.add(&NewVersion {
            character: "Alice", pose: "Sitting", version: "No hat", label: "Alice", source: &source,
            source_size: [100, 200], enlarged: Some(&source), plain: &RgbImage::new(100, 200), alpha: &alpha,
            crop: [0, 0, 100, 200], tip: None, items: Vec::new(), limit: None,
            place: Place { x: 900.0, y: 500.0, scale: 2.0 },
        })
        .unwrap();
        let names = || p.photos().unwrap().into_iter().map(|p| p.name).collect::<Vec<_>>();
        let name_of = |path: PathBuf| path.file_name().unwrap().to_string_lossy().into_owned();

        // Saved and opened again, exactly
        let first = shot(700.123456, 433.7, 1.23456);
        let one = name_of(p.save_photo(&first, 1920, None).unwrap());
        assert_eq!(p.photo(&one).unwrap(), (first.clone(), 1920));
        assert_eq!(p.photos().unwrap()[0].key.as_deref(), Some("alice/sitting/no-hat"));

        // A new one next to it, then a change of the first: still two
        let two = name_of(p.save_photo(&shot(600.0, 433.7, 1.23456), 1920, None).unwrap());
        assert_eq!(names().len(), 2);
        let moved = shot(701.123456, 433.7, 1.23456);
        let changed = name_of(p.save_photo(&moved, 2560, Some(&one)).unwrap());
        assert_eq!(p.photo(&changed).unwrap(), (moved.clone(), 2560));
        assert!(names().len() == 2 && names().contains(&two) && !names().contains(&one));
        // Too small a change for the name
        let same = name_of(p.save_photo(&shot(701.2, 433.7, 1.23456), 2560, Some(&changed)).unwrap());
        assert!(same == changed && p.photo(&same).unwrap().0.place.x == 701.2 && names().len() == 2);

        // A name somebody chose stays
        let folder = p.photo_folder();
        fs::rename(folder.join(&two), folder.join("my desktop.png")).unwrap();
        assert_eq!(p.photo("my desktop.png").unwrap().0.place.x, 600.0);
        p.save_photo(&first, 1920, Some("my desktop.png")).unwrap();
        assert!(names().len() == 2 && p.photo("my desktop.png").unwrap().0 == first);

        // A photo of an older version has only its name: the middle, 24.5 * 2 right of 700, is 211 left
        let old = "alice_sitting_no-hat_000000_left211_y500_zoom200.0_1920x1080.png";
        RgbImage::new(1920, 1080).save(folder.join(old)).unwrap();
        let (found, width) = p.photo(old).unwrap();
        assert_eq!((found.color, found.place.y, found.place.scale, width), ([0, 0, 0], 500.0, 2.0, 1920));
        assert!((found.place.x - 700.0).abs() <= 0.5, "{found:?}");
        assert_eq!(name_of(p.save_photo(&found, width, Some(old)).unwrap()), old);
        assert_eq!(p.photo(old).unwrap().0, found);

        // Other pictures are shown, but cannot be opened, and nothing outside of the folder can
        RgbImage::new(10, 10).save(folder.join("other.png")).unwrap();
        RgbImage::new(10, 10).save(folder.join(old.replace("alice", "bob"))).unwrap();
        assert_eq!(p.photos().unwrap().iter().filter(|p| p.key.is_none()).count(), 2);
        assert_eq!(p.photo("other.png").unwrap_err().code, "notAPhoto");
        assert_eq!(p.photo("../wallpaper/scene.json").unwrap_err().code, "gone");
        assert_eq!(p.save_photo(&first, 1920, Some("missing.png")).unwrap_err().code, "gone");
        assert!(fs::read_dir(&folder).unwrap().all(|f| f.unwrap().path().extension().unwrap() == "png"));
    }
}
