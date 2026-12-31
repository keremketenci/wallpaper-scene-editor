//! Brings back what `Project::remove` and `Project::edit` keep in `characters/_removed`: characters
//! that were removed, and pictures from before an edit.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{Local, NaiveDateTime, TimeZone};
use serde::{Deserialize, Serialize};

use crate::cutout::{self, Background, Kind};
use crate::problem::{At, Problem, Result};
use crate::project::{BEFORE_EDIT, Place, Project, REMOVED_TIME, Version, Wallpaper, read, slug, subfolders, tidy, write};

/// Where a removed character stood, in its folder.
pub(crate) const PLACE: &str = "place.json";

/// What is written there.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Stood {
    #[serde(flatten)]
    pub place: Place,
    #[serde(default)]
    pub first: Instead,
}

/// If the removed version was the default one: the numbers of those that are shown instead since then, for its
/// character and at the start.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Instead {
    pub character: Option<String>,
    pub start: Option<String>,
}

/// Something that can be brought back.
#[derive(Debug, Serialize)]
pub struct Removed {
    /// Name of its folder.
    pub name: String,
    pub label: String,
    /// The picture of a version that is still there, from before an edit.
    pub edit: bool,
    /// Milliseconds since 1970.
    pub time: i64,
}

/// Reads a folder in `characters/_removed`. `None` if it was not made by this program or is not
/// complete anymore.
fn kept(name: &str, folder: PathBuf) -> Option<(Version, bool, NaiveDateTime)> {
    let (rest, edit) = name.strip_suffix(BEFORE_EDIT).map_or((name, false), |rest| (rest, true));
    let (key, time) = rest.rsplit_once(' ')?;
    let time = NaiveDateTime::parse_from_str(time, REMOVED_TIME).ok()?;
    let key = key.replace('_', "/");
    let v = Version::load(folder, key).ok()?;
    (v.key.split('/').count() == 3 && v.picture().is_file()).then_some((v, edit, time))
}

/// The edits of a version never change its number and the size of its picture.
fn same(a: &Version, b: &Version) -> bool {
    a.key == b.key && a.info.id == b.info.id && a.info.size == b.info.size
}

impl Project {
    fn removed_folder(&self) -> PathBuf {
        self.characters().join("_removed")
    }

    /// Everything that can be brought back, the newest first.
    pub fn removed(&self) -> Result<Vec<Removed>> {
        let folder = self.removed_folder();
        if !folder.is_dir() {
            return Ok(Vec::new());
        }
        let versions = self.versions()?;
        let mut found = Vec::new();
        for (name, folder) in subfolders(&folder)? {
            let Some((v, edit, time)) = kept(&name, folder) else { continue };
            let now = versions.iter().find(|now| same(now, &v));
            if edit && now.is_none() {
                continue; // that version is gone, or was added again
            }
            // It may have another name by now
            let label = now.filter(|_| edit).map_or(v.info.label, |now| now.info.label.clone());
            let time = Local.from_local_datetime(&time).earliest().map_or(0, |t| t.timestamp_millis());
            found.push(Removed { name, label, edit, time });
        }
        found.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| a.name.cmp(&b.name)));
        Ok(found)
    }

    /// After a version got another name: its earlier pictures still belong to it.
    pub(crate) fn rename_edits(&self, old: &Version, key: &str) {
        for (name, folder) in subfolders(&self.removed_folder()).unwrap_or_default() {
            let Some((v, true, _)) = kept(&name, folder) else { continue };
            let Some(end) = name.strip_prefix(&v.key.replace('/', "_")).filter(|_| same(&v, old)) else { continue };
            let new = Version { key: key.to_owned(), ..v.clone() };
            if fs::rename(v.picture(), new.picture()).is_ok() {
                let _ = fs::rename(&v.folder, v.folder.with_file_name(format!("{}{end}", key.replace('/', "_"))));
            }
        }
    }

    /// One of them, by the name of its folder.
    pub fn removed_version(&self, name: &str) -> Result<Version> {
        self.find(name).map(|(v, _)| v)
    }
    fn find(&self, name: &str) -> Result<(Version, bool)> {
        let gone = || Problem::new("gone", name);
        let (_, folder) =
            subfolders(&self.removed_folder())?.into_iter().find(|(n, _)| n == name).ok_or_else(gone)?;
        kept(name, folder).map(|(v, edit, _)| (v, edit)).ok_or_else(gone)
    }

    /// Brings one of them back. Returns the key of the version.
    pub fn restore(&self, name: &str) -> Result<String> {
        let (v, edit) = self.find(name)?;
        if edit { self.undo_edit(&v) } else { self.put_back(v) }
    }

    /// The name, the place and the motion stay as they are now. What is replaced is kept, so this
    /// can be undone in the same way.
    fn undo_edit(&self, old: &Version) -> Result<String> {
        if !same(&self.version(&old.key)?, old) {
            return Err(Problem::new("gone", &old.info.label));
        }
        self.replace(&old.key, |v| {
            let mut files = vec![v.picture()];
            if v.cigarette()?.is_some() {
                files.extend(v.cigarette_pictures());
            }
            for file in &files {
                let from = old.folder.join(file.file_name().unwrap_or_default());
                fs::copy(&from, file).at(&from)?;
            }
            v.info.tip = old.info.tip;
            v.info.items.clone_from(&old.info.items);
            v.info.no_cigarette = old.info.no_cigarette;
            v.info.background_limit = old.info.background_limit;
            Ok(true)
        })?;
        // The wallpaper has exactly this now
        let _ = fs::remove_dir_all(&old.folder);
        Ok(old.key.clone())
    }

    fn put_back(&self, mut v: Version) -> Result<String> {
        let versions = self.versions()?;
        let place = self.old_place(&v)?;
        let first = read(&v.folder.join(PLACE)).ok().and_then(|p| serde_json::from_value::<Stood>(p).ok()).map_or_else(Instead::default, |s| s.first);
        let (from, old_info, old_picture) = (v.folder.clone(), v.info.clone(), v.picture());

        // Its folder, its name in the list or its number may be used by another one by now
        let (names, key) = (v.info.version.clone(), v.key.clone());
        let parent = key.rsplit_once('/').map_or("", |(parent, _)| parent);
        let folder_of = |key: &str| key.split('/').fold(self.characters(), |folder, part| folder.join(part));
        let mut n = 1;
        while folder_of(&v.key).exists() {
            n += 1;
            v.info.version = format!("{names} ({n})");
            v.key = format!("{parent}/{}", slug(&v.info.version));
        }
        let label = v.info.label.clone();
        let mut n = 1;
        while versions.iter().any(|other| other.info.label == v.info.label) {
            n += 1;
            v.info.label = format!("{label} ({n})");
        }
        if versions.iter().map(|v| v.info.id).any(|id| id == v.info.id) {
            v.info.id = self.new_number()?;
        }

        v.folder = folder_of(&v.key);
        let parent = v.folder.parent().unwrap_or(&v.folder);
        fs::create_dir_all(parent).at(parent)?;
        if let Err(e) = fs::rename(&from, &v.folder).at(&from) {
            tidy(parent, &self.characters());
            return Err(e);
        }
        let moved = v.folder.join(old_picture.file_name().unwrap_or_default());
        let store = || -> Result<()> {
            if moved != v.picture() {
                fs::rename(&moved, v.picture()).at(&moved)?;
            }
            v.save()?;
            let (mut w, _) = self.put_pictures(&v)?;
            w.place(&v, place)?;
            // It is the default one again, unless another one was picked meanwhile
            let still = |now: Option<String>, then: &Option<String>| now.is_some() && now == *then;
            let character = still(w.shown_for(&versions, &v), &first.character);
            let start = still(w.shown_at_start(&versions), &first.start);
            if character || start {
                w.make_default(&self.versions()?, &v, start);
            }
            self.save(&mut w)
        };
        if let Err(problem) = store() {
            self.remove_assets(&v);
            if v.picture().exists() {
                let _ = fs::rename(v.picture(), &moved);
            }
            let _ = write(&v.folder.join("info.json"), &old_info);
            let _ = fs::rename(&v.folder, &from);
            tidy(parent, &self.characters());
            return Err(problem);
        }
        let _ = fs::remove_file(v.folder.join(PLACE));
        Ok(v.key)
    }

    /// Where a removed character stood. Older versions of this program did not write it down.
    fn old_place(&self, v: &Version) -> Result<Place> {
        let written = |path: &Path| serde_json::from_value(read(path).ok()?).ok();
        if let Some(place) = written(&v.folder.join(PLACE)) {
            return Ok(place);
        }
        for (_, folder) in subfolders(&self.root.join("backups")).unwrap_or_default().iter().rev() {
            let w = Wallpaper::read(&folder.join("scene.json"), &folder.join("project.json"));
            let Ok(w) = w else { continue };
            // Another one may have had the same names meanwhile
            if let (true, Ok(place)) = (w.lists(v), w.place_of(v)) {
                return Ok(place);
            }
        }
        if let (Some(source), Some(crop)) = (v.info.source_size, v.info.crop) {
            let factor = f64::from(v.info.size[0]) / (crop[2] - crop[0]) as f64;
            if let Some(place) = self.same_spot(&v.info.character, &v.info.pose, source, crop, factor, v.info.size)? {
                return Ok(place);
            }
        }
        let picture = cutout::open(&v.picture())?;
        let size = cutout::guess_size(&picture, &Background { kind: Kind::Clear, color: [0; 3] });
        Ok(cutout::auto_place(&cutout::alpha(&picture), size))
    }
}

#[cfg(test)]
mod tests {
    use image::{GrayImage, Rgba, RgbImage, RgbaImage};

    use super::*;
    use crate::items::{self, Item};
    use crate::project::NewVersion;
    use crate::templates::Start;

    #[test]
    fn everything_can_be_brought_back() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::Empty, None).unwrap();
        let p = Project::open(&root).unwrap();
        let source = top.path().join("picture.png");
        RgbaImage::from_pixel(100, 200, Rgba([200, 100, 50, 255])).save(&source).unwrap();
        let (plain, alpha) = (RgbImage::new(100, 200), GrayImage::from_pixel(100, 200, image::Luma([255])));
        let place = Place { x: 900.0, y: 500.0, scale: 2.0 };
        let item = Item { kind: items::CIGARETTE.into(), x: 50.0, y: 40.0, length: 30.0, angle: 90.0, thickness: 1.0, on: true };
        let add = |character: &str| {
            p.add(&NewVersion {
                character, pose: "Standing", version: "Original", label: character, source: &source,
                source_size: [100, 200], enlarged: None, plain: &plain, alpha: &alpha, crop: [0, 0, 100, 200],
                tip: None, items: vec![item.clone()], limit: None, place,
            })
            .unwrap()
        };
        let texts = || ["scene.json", "project.json"].map(|f| fs::read_to_string(p.wallpaper().join(f)).unwrap());
        let list = || p.removed().unwrap().into_iter().map(|r| (r.label, r.edit)).collect::<Vec<_>>();
        let name = |n: usize| p.removed().unwrap().remove(n).name;
        let color = |key: &str| *cutout::open(&p.version(key).unwrap().picture()).unwrap().get_pixel(1, 1);
        let (alice, bob) = (add("Alice"), add("Bob"));
        assert!(list().is_empty());

        // An edit, back, and forth again. The new name and place stay
        let black = color(&alice.key);
        p.edit(&alice.key, Some(&RgbaImage::from_pixel(100, 200, Rgba([255, 0, 0, 255]))), None, Vec::new(), None).unwrap();
        let moved = Place { x: 700.0, ..place };
        p.change(&alice.key, Some("Alicia"), Some(moved)).unwrap();
        assert_eq!(list(), [("Alicia".to_owned(), true)]);
        assert_eq!(p.restore(&name(0)).unwrap(), alice.key);
        let v = p.version(&alice.key).unwrap();
        assert_eq!((color(&alice.key), v.info.items.len(), v.info.label.as_str()), (black, 1, "Alicia"));
        assert_eq!((p.place_of(&v).unwrap(), list().len()), (moved, 1));
        p.restore(&name(0)).unwrap();
        assert_eq!((color(&alice.key), p.version(&alice.key).unwrap().info.items.len()), (Rgba([255, 0, 0, 255]), 0));

        // A removed character has its place, number, files and settings again
        let before = texts();
        p.remove(&alice.key).unwrap();
        assert_eq!(list(), [("Alicia".to_owned(), false)]); // the edit has nothing to go to
        let backup = p.removed_version(&name(0)).unwrap().folder;
        assert!(backup.join(PLACE).exists());
        assert_eq!(p.restore(&name(0)).unwrap(), alice.key);
        let v = p.version(&alice.key).unwrap();
        assert_eq!((v.info.id, p.place_of(&v).unwrap()), (alice.info.id, moved));
        assert!(!v.folder.join(PLACE).exists() && !backup.exists());
        // While she was gone, Bob became the one that is shown at first
        let settings = |t: &[String; 2]| {
            let mut project: serde_json::Value = serde_json::from_str(&t[1]).unwrap();
            project["general"]["properties"]["charactername"]["value"].take();
            project
        };
        assert_eq!(settings(&texts()), settings(&before));
        assert_eq!(list(), [("Alicia".to_owned(), true)]);

        // Removed by an older version of the program: the place comes from the backups
        p.remove(&alice.key).unwrap();
        fs::remove_file(p.removed_version(&name(0)).unwrap().folder.join(PLACE)).unwrap();
        // Meanwhile there is another one with the same names
        let new = add("Alice");
        p.change(&new.key, Some("Alicia"), None).unwrap();
        let key = p.restore(&name(0)).unwrap();
        let v = p.version(&key).unwrap();
        assert_eq!((key.as_str(), v.info.version.as_str(), v.info.label.as_str()), ("alice/standing/original-2", "Original (2)", "Alicia (2)"));
        assert_eq!((v.info.id, p.place_of(&v).unwrap()), (alice.info.id, moved));
        assert!(v.picture().exists() && p.versions().unwrap().len() == 3);

        // Its number is used by another one, as it could happen with older versions
        p.remove(&bob.key).unwrap();
        let (folder, taken) = (p.removed_version(&name(0)).unwrap(), v.info.id);
        let mut info = folder.info.clone();
        info.id = taken;
        write(&folder.folder.join("info.json"), &info).unwrap();
        let bob = p.version(&p.restore(&name(0)).unwrap()).unwrap();
        assert!(bob.info.id > new.info.id && p.versions().unwrap().len() == 3);
        assert_eq!(p.restore("my own folder").unwrap_err().code, "gone");
    }

    /// A file that is in use must not leave half of it behind.
    #[test]
    fn nothing_is_lost_when_it_fails() {
        use std::os::windows::fs::OpenOptionsExt;
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::Empty, None).unwrap();
        let p = Project::open(&root).unwrap();
        let source = top.path().join("picture.png");
        RgbaImage::from_pixel(10, 20, Rgba([200, 100, 50, 255])).save(&source).unwrap();
        let (plain, alpha) = (RgbImage::new(10, 20), GrayImage::from_pixel(10, 20, image::Luma([255])));
        for version in ["Original", "Red"] {
            p.add(&NewVersion {
                character: "Alice", pose: "Standing", version, label: version, source: &source,
                source_size: [10, 20], enlarged: None, plain: &plain, alpha: &alpha, crop: [0, 0, 10, 20],
                tip: None, items: Vec::new(), limit: None, place: Place { x: 900.0, y: 500.0, scale: 2.0 },
            })
            .unwrap();
        }
        p.remove("alice/standing/red").unwrap();
        let files = |folder: &Path| {
            let (mut all, mut todo) = (Vec::new(), vec![folder.to_owned()]);
            while let Some(next) = todo.pop() {
                for entry in fs::read_dir(next).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() { todo.push(path) } else { all.push((path.clone(), fs::read(path).unwrap())) }
                }
            }
            all.sort();
            all
        };
        let all = || [files(&p.wallpaper()), files(&p.characters())];
        let before = all();
        let name = p.removed().unwrap().remove(0).name;
        {
            let project = p.wallpaper().join("project.json");
            let _open = fs::OpenOptions::new().read(true).share_mode(1).open(project).unwrap();
            assert_eq!(p.restore(&name).unwrap_err().code, "file");
        }
        assert!(all() == before);
        p.restore(&name).unwrap();
        assert_eq!(p.versions().unwrap().len(), 2);
    }

    #[test]
    fn the_default_one_is_the_default_again() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::Empty, None).unwrap();
        let p = Project::open(&root).unwrap();
        let source = top.path().join("picture.png");
        RgbaImage::from_pixel(10, 20, Rgba([200, 100, 50, 255])).save(&source).unwrap();
        let (plain, alpha) = (RgbImage::new(10, 20), GrayImage::from_pixel(10, 20, image::Luma([255])));
        let add = |character: &str, version: &str| {
            let label = format!("{character} {version}");
            p.add(&NewVersion {
                character, pose: "Standing", version, label: &label, source: &source,
                source_size: [10, 20], enlarged: None, plain: &plain, alpha: &alpha, crop: [0, 0, 10, 20],
                tip: None, items: Vec::new(), limit: None, place: Place { x: 900.0, y: 500.0, scale: 2.0 },
            })
            .unwrap()
            .key
        };
        let [blue, red, bob] = [("Alice", "Blue"), ("Alice", "Red"), ("Bob", "Original")].map(|(c, v)| add(c, v));
        let first = |key: &str| p.load().unwrap().shown_first(&p.versions().unwrap(), &p.version(key).unwrap());
        p.make_default(&red, true).unwrap();
        assert_eq!([first(&blue), first(&red), first(&bob)], [[false, false], [true, true], [true, false]]);

        // Another one takes its place until it is back
        let back = || p.restore(&p.removed().unwrap().remove(0).name).unwrap();
        p.remove(&red).unwrap();
        assert!(first(&blue)[0]);
        assert_eq!(back(), red);
        assert_eq!(first(&red), [true, true]);

        // Picked meanwhile: that stays
        p.remove(&red).unwrap();
        p.make_default(&bob, true).unwrap();
        back();
        assert_eq!([first(&red), first(&bob)], [[true, false], [true, true]]);

        // One that was not the default one does not become it
        p.remove(&blue).unwrap();
        back();
        assert_eq!([first(&blue), first(&red)], [[false, false], [true, false]]);
    }
}
