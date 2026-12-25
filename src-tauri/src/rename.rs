//! Gives a version another name: its folder, its files in the wallpaper, its layers, its photos and what
//! was kept from before its edits. Its number stays, so Wallpaper Engine keeps its settings.

use std::fs;

use crate::motion::MASKS;
use crate::problem::{At, Problem, Result};
use crate::project::{Project, Version, Wallpaper, slug, write};

impl Wallpaper {
    /// The layer shows the same picture under its new name. A name given in the editor stays.
    fn rename_layer(&mut self, layer: usize, old: &str, new: &str) {
        let name = |asset: &str| asset.trim_start_matches("characters/").to_owned();
        let layer = &mut self.objects_mut()[layer];
        layer["image"] = format!("models/{new}.json").into();
        if layer["name"] == name(old) {
            layer["name"] = name(new).into();
        }
    }
}

impl Project {
    /// `label` is the name in Wallpaper Engine, `None` leaves it. Returns the new key.
    pub fn rename(&self, key: &str, version: &str, label: Option<&str>) -> Result<String> {
        let old = self.version(key)?;
        let (name, folder) = (version.trim(), slug(version));
        if folder.is_empty() {
            return Err(Problem::new("namesMissing", ""));
        }
        let mut v = old.clone();
        v.info.version = name.to_owned();
        if let Some(label) = label {
            v.info.label = label.to_owned();
        }
        v.folder = old.folder.with_file_name(&folder);
        v.key = format!("{}/{folder}", key.rsplit_once('/').map_or("", |(pose, _)| pose));
        // Only other capitals, for example
        let same = v.key == old.key;
        if !same {
            if v.folder.exists() {
                return Err(Problem::new("versionExists", name));
            }
            fs::rename(&old.folder, &v.folder).at(&old.folder)?;
        }

        let picture = v.folder.join(old.picture().file_name().unwrap_or_default());
        let store = || -> Result<()> {
            if !same {
                fs::rename(&picture, v.picture()).at(&picture)?;
            }
            v.save()?;
            let mut w = self.load()?;
            if let Some(layer) = w.layer(&v).filter(|_| !same) {
                let place = w.place_of(&v)?;
                let cigarette = w.cigarette_layer(&old);
                self.put_motion(&v)?;
                w.rename_layer(layer, &old.asset(), &v.asset());
                if let Some(layer) = cigarette {
                    let [from, to] = [&old, &v].map(|v| v.asset() + "_cigarette");
                    self.put_asset(&to, &v.cigarette_pictures()[1])?;
                    w.rename_layer(layer, &from, &to);
                }
                w.place(&v, place)?;
            }
            w.list(&self.versions()?);
            self.save(&mut w)
        };
        if let Err(problem) = store() {
            // The wallpaper files are written last, so they still have the old name
            if !same {
                self.remove_assets(&v);
                if v.picture().exists() {
                    let _ = fs::rename(v.picture(), &picture);
                }
            }
            let _ = write(&v.folder.join("info.json"), &old.info);
            if !same {
                let _ = fs::rename(&v.folder, &old.folder);
            }
            return Err(problem);
        }
        if !same {
            // The wallpaper is done. What does not work here only leaves something behind
            self.remove_assets(&old);
            self.rename_edits(&old, &v.key);
            self.rename_photos(&old.key, &v.key);
        }
        Ok(v.key)
    }

    fn remove_assets(&self, v: &Version) {
        for part in ["", "_cigarette"].into_iter().chain(MASKS) {
            let _ = self.remove_asset(&(v.asset() + part));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use image::{GrayImage, Luma, Rgba, RgbImage, RgbaImage};

    use super::*;
    use crate::photos::Shot;
    use crate::project::{NewVersion, Place};
    use crate::templates::Start;

    fn files(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let (mut all, mut todo) = (Vec::new(), vec![folder.to_owned()]);
        while let Some(next) = todo.pop() {
            for entry in fs::read_dir(next).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() { todo.push(path) } else { all.push((path.clone(), fs::read(path).unwrap())) }
            }
        }
        all.sort();
        all
    }

    #[test]
    fn a_version_gets_another_name() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::CharacterStage).unwrap();
        let p = Project::open(&root).unwrap();
        let source = top.path().join("picture.png");
        RgbImage::new(100, 200).save(&source).unwrap();
        let (plain, alpha) = (RgbImage::new(100, 200), GrayImage::from_pixel(100, 200, Luma([255])));
        let place = Place { x: 900.0, y: 500.0, scale: 2.0 };
        let add = |version: &str| {
            p.add(&NewVersion {
                character: "Alice", pose: "Standing", version, label: version, source: &source,
                source_size: [100, 200], enlarged: None, plain: &plain, alpha: &alpha, crop: [0, 0, 100, 200],
                tip: None, items: Vec::new(), limit: None, place,
            })
            .unwrap()
        };
        let first = add("Original");
        let motion = crate::motion::tests::motion();
        let hair = GrayImage::from_fn(100, 200, |x, _| Luma([if x < 20 { 255 } else { 0 }]));
        p.save_motion(&first.key, motion, &hair).unwrap();
        p.edit(&first.key, Some(&RgbaImage::from_pixel(100, 200, Rgba([255, 0, 0, 255]))), None, Vec::new(), None).unwrap();
        let shot = |key: &str| Shot { key: key.into(), place, color: [1, 2, 3] };
        p.save_photo(&shot(&first.key), 640, None).unwrap();
        let mut w = p.load().unwrap();
        w.project["general"]["properties"]["charactersize1"]["value"] = 1.5.into();
        write(&p.wallpaper().join("project.json"), &w.project).unwrap();

        // If it fails, everything is as before
        let all = || [files(&p.wallpaper()), files(&p.characters()), files(&root.join("photos"))];
        let before = all();
        {
            use std::os::windows::fs::OpenOptionsExt;
            let project = p.wallpaper().join("project.json");
            let _open = fs::OpenOptions::new().read(true).share_mode(1).open(project).unwrap();
            assert_eq!(p.rename(&first.key, "White bikini", None).unwrap_err().code, "file");
        }
        assert!(all() == before);

        let key = p.rename(&first.key, " White bikini ", Some("Alice in white")).unwrap();
        assert_eq!(key, "alice/standing/white-bikini");
        let v = p.version(&key).unwrap();
        assert_eq!((v.info.id, v.info.version.as_str(), v.info.label.as_str()), (first.info.id, "White bikini", "Alice in white"));
        assert!(v.picture().exists() && p.place_of(&v).unwrap() == place && v.motion().unwrap().is_some());
        // Nothing has the old name anymore, and everything the wallpaper names is there
        let old = |path: &Path| path.to_string_lossy().contains("original");
        assert!(!all().iter().flatten().any(|(path, _)| old(path)), "{:?}", all().map(|a| a.into_iter().map(|f| f.0).filter(|f| old(f)).collect::<Vec<_>>()));
        let w = p.load().unwrap();
        assert!(!w.scene.to_string().contains("standing_original"));
        let layer = &w.objects()[w.layer(&v).unwrap()];
        assert_eq!((&layer["image"], &layer["name"]), (&"models/characters/alice/standing_white-bikini.json".into(), &"alice/standing_white-bikini".into()));
        for part in ["", "_hair"] {
            assert!(p.has_asset(&(v.asset() + part)), "{part}");
        }
        let properties = &w.project["general"]["properties"];
        assert_eq!((&properties["charactersize1"]["value"], &properties["character"]["options"][0]["label"]), (&1.5.into(), &"Alice in white".into()));
        assert_eq!(p.photos().unwrap()[0].key.as_deref(), Some(key.as_str()));
        assert_eq!(p.photo(&p.photos().unwrap()[0].name).unwrap(), (shot(&key), 640));

        // The name is free for another one, and the edit still belongs to the first
        let new = add("Original");
        assert!(new.key == first.key && new.info.id != v.info.id);
        let removed = p.removed().unwrap();
        assert_eq!((removed.len(), removed[0].label.as_str()), (1, "Alice in white"));
        assert_eq!(p.restore(&removed[0].name).unwrap(), key);
        assert_eq!(p.rename(&key, "original", None).unwrap_err().code, "versionExists");
        assert_eq!(p.rename(&key, " ", None).unwrap_err().code, "namesMissing");
        // Only the capitals
        assert_eq!(p.rename(&key, "White Bikini", None).unwrap(), key);
        assert_eq!(p.version(&key).unwrap().info.version, "White Bikini");
    }
}
