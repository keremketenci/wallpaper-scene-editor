//! What was set up for one version is copied to others of the same pose: how the body, the eyes or the hair move,
//! an accessory or the cigarette. Everything can be taken back once.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;

use serde::Deserialize;

use crate::accessories::Accessory;
use crate::items::{CIGARETTE, Item};
use crate::motion::{Motion, Part};
use crate::problem::{At, Problem, Result};
use crate::project::{Project, Version};

/// What is copied, one thing at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum What {
    Body,
    Eyes,
    Hair,
    /// An accessory by its number.
    Accessory(u32),
    /// The one that was added, not one that is part of the picture.
    Cigarette,
}

/// A version as it was before.
pub struct Kept {
    id: u64,
    accessories: Vec<Accessory>,
    items: Vec<Item>,
    no_cigarette: bool,
    /// How strong its smoke was, if a cigarette was copied.
    smoke: Option<f64>,
    motion: [Option<Vec<u8>>; 2],
    pictures: HashMap<OsString, Vec<u8>>,
    /// Its files after that. If they are others now, somebody changed it since.
    after: [Option<Vec<u8>>; 3],
}

fn motion_files(v: &Version) -> [PathBuf; 2] {
    [v.motion_file(), v.hair_file()]
}
fn state(v: &Version) -> [Option<Vec<u8>>; 3] {
    let [motion, hair] = motion_files(v);
    [v.folder.join("info.json"), motion, hair].map(|f| fs::read(f).ok())
}
fn pictures(v: &Version) -> Result<HashMap<OsString, Vec<u8>>> {
    let folder = v.folder.join("accessories");
    let Ok(files) = fs::read_dir(&folder) else { return Ok(HashMap::new()) };
    files.flatten().map(|f| Ok((f.file_name(), fs::read(f.path()).at(&f.path())?))).collect()
}

/// `old` with the body, the eyes or the hair of `new`. Without an old one the rest does not move.
fn with(what: What, old: Option<Motion>, new: Motion) -> Motion {
    let mut all = old.unwrap_or_else(|| {
        let still = |p: &Part| Part { strength: 0.0, ..p.clone() };
        Motion {
            sway: still(&new.sway), legs: still(&new.legs), breathing: still(&new.breathing),
            eyes: Vec::new(), hair: None, ..new.clone()
        }
    });
    all.on = true;
    match what {
        What::Body => Motion { eyes: all.eyes, blink: all.blink, hair: all.hair, ..new },
        What::Eyes => Motion { eyes: new.eyes, blink: new.blink, ..all },
        What::Hair => Motion { hair: new.hair, ..all },
        What::Accessory(_) | What::Cigarette => all,
    }
}

impl Project {
    fn copy_to(&self, from: &Version, what: What, v: &Version) -> Result<bool> {
        if let What::Accessory(id) = what {
            return self.copy_accessory(from, id, v);
        }
        if what == What::Cigarette {
            return self.copy_cigarette(from, v);
        }
        let Some((new, hair)) = self.motion_like(v, from)? else { return Ok(false) };
        let hair = if what == What::Hair { hair } else { v.hair()? };
        self.save_motion(&v.key, with(what, v.motion()?, Motion { on: true, ..new }), &hair)?;
        Ok(true)
    }

    /// Copies something to other versions. Either all of them change or none. Returns what takes it back, and the
    /// keys of those where its spot was not found: they do not change.
    pub fn copy(&self, key: &str, what: What, to: &[String], progress: impl Fn(f64)) -> Result<(Vec<Kept>, Vec<String>)> {
        let from = self.version(key)?;
        let motion = from.motion()?;
        let there = match what {
            What::Accessory(_) => true,
            What::Cigarette => from.layers().any(|i| i.kind == CIGARETTE),
            What::Body => motion.is_some(),
            What::Eyes => motion.is_some_and(|m| !m.eyes.is_empty()),
            What::Hair => motion.is_some_and(|m| m.hair.is_some()),
        };
        if !there {
            return Err(Problem::new("nothingToCopy", &from.info.label));
        }
        let (mut done, mut missing) = (Vec::new(), Vec::new());
        for (n, key) in to.iter().filter(|k| **k != from.key).enumerate() {
            let copied = self.version(key).and_then(|v| {
                let before = motion_files(&v).map(|f| fs::read(f).ok());
                let mut kept = Kept {
                    id: v.info.id, accessories: v.info.accessories.clone(), motion: before,
                    items: self.items_of(&v)?.into_iter().take(v.info.items.len()).collect(), no_cigarette: v.info.no_cigarette,
                    smoke: if what == What::Cigarette { Some(self.smoke_opacity(&v)?) } else { None },
                    pictures: pictures(&v)?,
                    after: [const { None }; 3],
                };
                match self.copy_to(&from, what, &v) {
                    Ok(true) => {
                        kept.after = state(&self.version(key)?);
                        Ok(Some(kept))
                    }
                    Ok(false) => Ok(None),
                    Err(problem) => {
                        let _ = self.undo_copy(&kept);
                        Err(problem)
                    }
                }
            });
            match copied {
                Ok(Some(kept)) => done.push(kept),
                Ok(None) => missing.push(key.clone()),
                Err(problem) => {
                    for kept in &done {
                        let _ = self.undo_copy(kept);
                    }
                    return Err(problem);
                }
            }
            progress((n + 1) as f64 / to.len() as f64);
        }
        Ok((done, missing))
    }

    /// Takes a copy back. Nothing happens if one of the versions was changed since.
    pub fn take_back(&self, all: &[Kept]) -> Result<()> {
        for kept in all {
            let v = self.numbered(kept.id)?;
            if state(&v) != kept.after {
                return Err(Problem::new("changedSince", &v.info.label));
            }
        }
        all.iter().try_for_each(|kept| self.undo_copy(kept))
    }

    fn numbered(&self, id: u64) -> Result<Version> {
        self.versions()?.into_iter().find(|v| v.info.id == id).ok_or_else(|| Problem::new("gone", id))
    }

    fn undo_copy(&self, kept: &Kept) -> Result<()> {
        let v = self.numbered(kept.id)?;
        for (file, data) in motion_files(&v).iter().zip(&kept.motion) {
            match data {
                Some(data) => fs::write(file, data).at(file)?,
                None if file.exists() => fs::remove_file(file).at(file)?,
                None => {}
            }
        }
        let folder = v.folder.join("accessories");
        for (name, data) in &kept.pictures {
            fs::write(folder.join(name), data).at(&folder.join(name))?;
        }
        if v.info.items != kept.items || v.info.no_cigarette != kept.no_cigarette {
            self.put_others(&v.key, kept.items.clone(), kept.no_cigarette)?;
        }
        if let Some(smoke) = kept.smoke {
            self.set_smoke_opacity(&v.key, smoke)?;
        }
        // Writes the pictures in the wallpaper again, so those that came with the copy can go after it
        self.set_accessories(&v.key, kept.accessories.clone())?;
        for name in pictures(&v)?.into_keys().filter(|name| !kept.pictures.contains_key(name)) {
            fs::remove_file(folder.join(&name)).at(&folder.join(&name))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use image::{GrayImage, Luma, Rgb, RgbImage};

    use super::*;
    use crate::motion::tests::motion;
    use crate::project::{NewVersion, Place};
    use crate::templates::Start;

    #[test]
    fn only_one_part_is_copied_and_can_be_taken_back() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::Empty, None).unwrap();
        let p = Project::open(&root).unwrap();
        let source = top.path().join("picture.png");
        let plain = RgbImage::from_fn(100, 200, |x, y| Rgb([(x * 7 % 200) as u8, (y * 5 % 200) as u8, (x * y % 90) as u8]));
        plain.save(&source).unwrap();
        let add = |character: &str, version: &str| {
            p.add(&NewVersion {
                character, pose: "Standing", version, label: version, source: &source, source_size: [100, 200],
                enlarged: None, plain: &plain, alpha: &GrayImage::from_pixel(100, 200, Luma([255])), crop: [0, 0, 100, 200],
                tip: None, items: Vec::new(), limit: None, place: Place { x: 900.0, y: 500.0, scale: 0.5 },
            })
            .unwrap()
            .key
        };
        let keys = [add("Alice", "Original"), add("Alice", "White"), add("Bob", "Original")];
        let saved = |key: &str| p.version(key).unwrap().motion().unwrap();
        let empty = GrayImage::new(100, 200);
        let painted = GrayImage::from_fn(100, 200, |x, _| Luma([if x < 10 { 255 } else { 0 }]));
        p.save_motion(&keys[0], motion(), &painted).unwrap();
        let mut other = Motion { hair: None, ..motion() };
        (other.sway.strength, other.blink.pause) = (0.25, 0.5);
        p.save_motion(&keys[1], other, &empty).unwrap();
        let before = saved(&keys[1]);

        let (kept, missing) = p.copy(&keys[0], What::Body, &keys, |_| ()).unwrap();
        assert!(kept.len() == 2 && missing.is_empty(), "{missing:?}");
        let new = saved(&keys[1]).unwrap();
        assert_eq!((new.sway.strength, new.blink.pause, new.hair.is_some()), (1.0, 0.5, false));
        // Bob never moved, so only his body does now
        let bob = saved(&keys[2]).unwrap();
        assert!(bob.on && bob.eyes.is_empty() && bob.hair.is_none() && bob.sway.strength == 1.0);

        p.take_back(&kept).unwrap();
        assert!(saved(&keys[1]) == before && saved(&keys[2]).is_none());

        let (kept, _) = p.copy(&keys[0], What::Hair, &keys[1..], |_| ()).unwrap();
        let new = saved(&keys[1]).unwrap();
        assert_eq!((new.sway.strength, new.hair.is_some()), (0.25, true));
        let hair = p.version(&keys[1]).unwrap().hair().unwrap();
        assert!(hair.get_pixel(3, 50)[0] > 200 && hair.get_pixel(50, 50)[0] == 0);
        let bob = saved(&keys[2]).unwrap();
        assert!(bob.hair.is_some() && [bob.sway, bob.legs, bob.breathing].iter().all(|part| part.strength == 0.0));

        // Somebody went on from there
        let mut changed = saved(&keys[1]).unwrap();
        changed.sway.strength = 0.75;
        p.save_motion(&keys[1], changed, &hair).unwrap();
        assert_eq!(p.take_back(&kept).err().unwrap().code, "changedSince");
        assert!(saved(&keys[2]).is_some());

        p.copy(&keys[0], What::Eyes, &keys[1..2], |_| ()).unwrap();
        let new = saved(&keys[1]).unwrap();
        assert_eq!((new.sway.strength, new.blink.pause), (0.75, 2.0));
        let still = Motion { eyes: Vec::new(), ..motion() };
        p.save_motion(&keys[0], still, &painted).unwrap();
        assert_eq!(p.copy(&keys[0], What::Eyes, &keys[1..], |_| ()).err().unwrap().code, "nothingToCopy");
    }

    #[test]
    fn a_cigarette_is_copied_unless_the_picture_has_one() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::CharacterStage, None).unwrap();
        let p = Project::open(&root).unwrap();
        let source = top.path().join("picture.png");
        let line = |x: u32, y: u32| (x * 7 + y * 3) % 41 < 3 || (x + 2 * y) % 57 < 3;
        let add = |version: &str, left: u32, tip: Option<[i64; 2]>, items: Vec<Item>| {
            // The same picture, a little further to the left
            let color = |x, y| Rgb(if line(x + left, y) { [120, 90, 80] } else { [230, 200, 190] });
            let plain = RgbImage::from_fn(200, 400, color);
            plain.save(&source).unwrap();
            p.add(&NewVersion {
                character: "Alice", pose: "Standing", version, label: version, source: &source, source_size: [200, 400],
                enlarged: None, plain: &plain, alpha: &GrayImage::from_pixel(200, 400, Luma([255])), crop: [0, 0, 200, 400],
                tip, items, limit: None, place: Place { x: 900.0, y: 500.0, scale: 0.5 },
            })
            .unwrap()
            .key
        };
        let item = |x: f64, on: bool| Item { kind: CIGARETTE.into(), x, y: 150.0, length: 30.0, angle: 25.0, thickness: 1.0, on };
        let from = add("Original", 0, None, vec![item(100.0, true)]);
        let to = [add("Without", 4, None, vec![]), add("Off", 0, None, vec![item(20.0, false)]), add("Drawn", 0, Some([50, 60]), vec![])];
        let smoke = |key: &str| p.smoke_opacity(&p.version(key).unwrap()).unwrap();
        p.set_smoke_opacity(&from, 0.3).unwrap();
        p.set_smoke_opacity(&to[1], 0.9).unwrap();
        let info = |key: &str| fs::read(p.version(key).unwrap().folder.join("info.json")).unwrap();
        let before = [0, 1, 2].map(|n| info(&to[n]));

        let (kept, missing) = p.copy(&from, What::Cigarette, &to, |_| ()).unwrap();
        assert_eq!((kept.len(), &missing), (2, &vec![to[2].clone()]));
        let items = |key: &str| p.items_of(&p.version(key).unwrap()).unwrap();
        let new = items(&to[0]);
        assert!(new.len() == 1 && new[0].on && (new[0].x - 96.0).abs() < 1.5 && (new[0].y - 150.0).abs() < 1.5, "{new:?}");
        assert_eq!((new[0].length, new[0].angle), (30.0, 25.0));
        // It was off there by default
        let off = items(&to[1]);
        assert!(off.len() == 1 && !off[0].on && (off[0].x - 100.0).abs() < 1.5, "{off:?}");

        assert_eq!((smoke(&to[0]), smoke(&to[1])), (0.3, 0.3));

        p.take_back(&kept).unwrap();
        assert_eq!(smoke(&to[1]), 0.9);
        assert!([0, 1, 2].map(|n| info(&to[n])) == before && items(&to[0]).is_empty());
        assert!(p.removed().unwrap().is_empty(), "copies are not listed as changed pictures");
        p.put_others(&from, Vec::new(), true).unwrap();
        assert_eq!(p.copy(&from, What::Cigarette, &to, |_| ()).err().unwrap().code, "nothingToCopy");
    }
}
