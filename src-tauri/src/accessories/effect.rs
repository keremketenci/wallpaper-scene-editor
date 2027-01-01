//! The accessories in the wallpaper: an effect for each one, and its switch and color in Wallpaper Engine.

use std::fs;

use image::DynamicImage;
use serde_json::{Map, Value, json};

use super::{Accessory, Cut, Painted};
use crate::motion::{VERTEX, make_room, put_effect_files};
use crate::choose::when;
use crate::problem::{At, Problem, Result};
use crate::project::{Project, Version, Wallpaper, order};

pub(crate) const EFFECT: &str = "effects/accessory/effect.json";
const FRAGMENT: &str = include_str!("accessory.frag");
/// A line of text above all of them, the cigarette included, in the category "Character". Wallpaper Engine
/// has no categories inside of others.
pub(crate) const HEADING: &str = "headingaccessories";
/// The categories of older versions of this program.
const OLD_GROUPS: [&str; 2] = ["groupaccessories", "groupcigarette"];
/// Its picture, followed by its number.
const ASSET: &str = "_accessory-";
const COLOR: &str = "color";

/// Its switch in Wallpaper Engine.
pub(crate) fn setting(v: &Version, id: u32) -> String {
    format!("accessory{}_{id}", v.info.id)
}

/// The setting for its color.
fn color_setting(v: &Version, id: u32) -> String {
    setting(v, id) + COLOR
}

/// A color as Wallpaper Engine writes it.
fn written(color: [u8; 3]) -> String {
    color.map(|n| format!("{:.5}", f64::from(n) / 255.0)).join(" ")
}

fn is_setting(name: &str) -> bool {
    let numbers = name.strip_suffix(COLOR).unwrap_or(name).strip_prefix("accessory").and_then(|n| n.split_once('_'));
    let number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    numbers.is_some_and(|(version, id)| number(version) && number(id))
}

fn asset(v: &Version, id: u32) -> String {
    format!("{}{ASSET}{id}", v.asset())
}

/// Puts the accessories and the cigarette below the settings of the character. Only once: what was moved in the
/// editor afterwards stays there.
fn gather(properties: &mut Map<String, Value>) {
    let of_cigarette = |name: &str| name.starts_with("cigarette");
    let ours = |name: &str| is_setting(name) || of_cigarette(name);
    let old = OLD_GROUPS.iter().filter(|group| properties.shift_remove(**group).is_some()).count() > 0;
    if !properties.keys().any(|name| ours(name)) {
        properties.shift_remove(HEADING);
        return;
    }
    if properties.contains_key(HEADING) && !old {
        return;
    }
    properties.shift_remove(HEADING);
    // The same place for the settings of different characters stays the same one
    let place = |name: &str, p: &Value| (of_cigarette(name), order(p));
    let mut places: Vec<_> = properties.iter().filter(|(name, _)| ours(name)).map(|(name, p)| place(name, p)).collect();
    places.sort_unstable();
    places.dedup();
    let at = Wallpaper::after_character(properties);
    // The others only move as far as they have to
    let next = properties.iter().filter(|(name, p)| !ours(name) && order(p) >= at).map(|(_, p)| order(p)).min();
    let room = next.map_or(0, |next| (at + 1 + places.len() as i64 - next).max(0));
    for (name, p) in properties.iter_mut() {
        if ours(name) {
            let n = places.iter().position(|other| *other == place(name, p)).unwrap_or(0) as i64;
            p["order"] = (at + 1 + n).into();
        } else if order(p) >= at {
            p["order"] = (order(p) + room).into();
        }
    }
    properties.insert(HEADING.into(), json!({
        "index": 0, "order": at, "text": "<hr><b>Accessories</b>", "type": "text", "value": "",
    }));
}

impl Project {
    /// The pictures of what a version wears. Those of others that it does not have anymore go.
    pub(crate) fn put_accessories(&self, v: &Version) -> Result<()> {
        self.remove_accessories(&v.asset())?;
        for a in &v.info.accessories {
            self.put_texture(&asset(v, a.id), &DynamicImage::from(v.accessory(a.id)?.0))?;
        }
        if v.info.accessories.is_empty() { Ok(()) } else { self.put_accessory_effect() }
    }

    pub(crate) fn remove_accessories(&self, version: &str) -> Result<()> {
        let path = self.wallpaper().join("materials").join(version);
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else { return Ok(()) };
        let start = format!("{}{ASSET}", name.to_string_lossy());
        let Ok(files) = fs::read_dir(folder) else { return Ok(()) };
        for file in files.flatten().filter(|f| f.file_name().to_string_lossy().starts_with(&start)) {
            fs::remove_file(file.path()).at(&file.path())?;
        }
        Ok(())
    }

    pub(crate) fn put_accessory_effect(&self) -> Result<()> {
        put_effect_files(&self.wallpaper(), "accessory", "Accessory", FRAGMENT, VERTEX)
    }

    /// Adds what was cut out to a version. Returns its number.
    pub fn add_accessory(&self, key: &str, name: &str, on: bool, cut: &Cut) -> Result<u32> {
        self.put_new(key, name, on, cut, None)
    }
    /// The same in a way that it can be painted again.
    pub fn add_painted(&self, key: &str, name: &str, on: bool, painted: &Painted) -> Result<u32> {
        self.put_new(key, name, on, painted.cut, Some(painted))
    }
    fn put_new(&self, key: &str, name: &str, on: bool, cut: &Cut, painted: Option<&Painted>) -> Result<u32> {
        let v = self.version(key)?;
        let folder = v.folder.join("accessories");
        fs::create_dir_all(&folder).at(&folder)?;
        // Pictures of those that were taken out stay: an older state may still need them
        let mut id = 1;
        while v.info.accessories.iter().any(|a| a.id == id) || v.accessory_file(id, false).exists() {
            id += 1;
        }
        let files = [v.accessory_file(id, false), v.accessory_file(id, true)];
        let store = || -> Result<()> {
            cut.with.0.save(&files[0]).at(&files[0])?;
            if let Some(without) = &cut.without {
                without.0.save(&files[1]).at(&files[1])?;
            }
            if let Some(painted) = painted {
                self.keep(&v, id, painted)?;
            }
            let mut all = v.info.accessories.clone();
            let layer = all.iter().map(|a| a.layer).max().unwrap_or(0);
            all.push(Accessory {
                id, name: name.to_owned(), on, area: cut.area, moved: [0.0; 2], scale: 1.0, drawn: cut.without.is_some(),
                fixed: false, paint: None, made: painted.map(|p| p.made.clone()), layer,
            });
            self.set_accessories(key, all)
        };
        let done = store();
        if done.is_err() {
            files.iter().chain(&v.redo_files(id)).for_each(|f| drop(fs::remove_file(f)));
        }
        done.map(|()| id)
    }

    /// Changes names, places and what is worn at first. Those that are missing in the list go.
    pub fn set_accessories(&self, key: &str, all: Vec<Accessory>) -> Result<()> {
        let mut v = self.version(key)?;
        let all: Vec<_> = all.into_iter().map(Accessory::fitted).collect();
        if all.iter().any(|a| a.name.is_empty()) {
            return Err(Problem::new("namesMissing", ""));
        }
        let place = self.place_of(&v)?;
        let old = std::mem::replace(&mut v.info.accessories, all);
        let store = || -> Result<()> {
            v.save()?;
            // The eyes may be free now, or behind something
            self.refresh_motion(&v)?;
            let (mut w, _) = self.put_pictures(&v)?;
            w.place(&v, place)?;
            let mut set = |name: String, value: Value| {
                let properties = w.project["general"]["properties"].as_object_mut();
                if let Some(setting) = properties.and_then(|p| p.get_mut(&name)) {
                    setting["value"] = value;
                }
            };
            for a in &v.info.accessories {
                let before = old.iter().find(|o| o.id == a.id);
                if before.is_none_or(|o| o.on != a.on) {
                    set(setting(&v, a.id), a.on.into());
                }
                if let Some(paint) = a.paint.filter(|p| before.is_none_or(|o| o.paint != Some(*p))) {
                    set(color_setting(&v, a.id), written(paint.color).into());
                }
            }
            self.save(&mut w)
        };
        let done = store();
        if done.is_err() {
            v.info.accessories = old.clone();
            let _ = v.save();
            let _ = self.refresh_motion(&v);
            let _ = self.put_pictures(&v);
        }
        done
    }
}

impl Wallpaper {
    /// Gives every version the effects for what it wears, and shows the settings of the chosen one.
    pub(crate) fn accessories(&mut self, versions: &[Version]) -> Result<()> {
        let mut settings = Vec::new();
        for v in versions {
            let Some(layer) = self.layer(v) else { continue };
            self.put_accessory_effects(layer, v)?;
            for a in &v.info.accessories {
                let (switch, shown) = (setting(v, a.id), when(versions, &v.value()));
                if let Some(paint) = a.paint {
                    let shown = if a.fixed { shown.clone() } else { format!("{shown} && {switch}.value") };
                    let color = json!({
                        "condition": shown, "index": 0, "text": format!("{} color", a.name), "type": "color",
                        "value": written(paint.color),
                    });
                    settings.push((color_setting(v, a.id), color));
                }
                if !a.fixed {
                    let on = json!({ "condition": shown, "index": 0, "text": a.name, "type": "bool", "value": a.on });
                    // Before its color
                    let at = settings.len() - usize::from(a.paint.is_some());
                    settings.insert(at, (switch, on));
                }
            }
        }
        let Some(properties) = self.project["general"]["properties"].as_object_mut() else { return Ok(()) };
        properties.retain(|name, _| !is_setting(name) || settings.iter().any(|(own, _)| own == name));
        // New ones follow the ones before them
        let mut before = properties.get(HEADING).map_or_else(|| Self::after_character(properties) - 1, order);
        for (name, mut setting) in settings {
            if let Some(old) = properties.get_mut(&name) {
                // Its value stays as it was set
                old["text"] = setting["text"].take();
                old["condition"] = setting["condition"].take();
                before = order(old);
            } else {
                before += 1;
                make_room(properties, before);
                setting["order"] = before.into();
                properties.insert(name, setting);
            }
        }
        gather(properties);
        Ok(())
    }

    fn put_accessory_effects(&mut self, layer: usize, v: &Version) -> Result<()> {
        let mut next = self.top_id();
        let room = v.room()?;
        let layer = &mut self.objects_mut()[layer];
        let mut old = Vec::new();
        if let Some(effects) = layer.get_mut("effects").and_then(Value::as_array_mut) {
            effects.retain(|e| {
                let ours = e["file"] == EFFECT;
                if ours {
                    old.push(e.clone());
                }
                !ours
            });
        }
        let mut id = |old: &Value| {
            next += 1;
            if old.is_null() { next.into() } else { old.clone() }
        };
        let effects: Vec<Value> = v.in_order().map(|a| {
            let texture = asset(v, a.id);
            let before = old.iter().find(|e| e["passes"][0]["textures"][1] == texture.as_str()).cloned().unwrap_or_default();
            let place = a.place().map(|n| format!("{n:.5}")).join(" ");
            let [w, h] = v.info.size.map(f64::from);
            let mut values = json!({ "size": format!("{w:.5} {h:.5}"), "room": room, "place": place });
            if let Some(paint) = a.paint {
                values["painted"] = 1.into();
                values["own"] = written(paint.own).into();
                values["color"] = json!({ "user": color_setting(v, a.id), "value": written(paint.color) });
            }
            let visible = if a.fixed { true.into() } else { json!({ "user": setting(v, a.id), "value": a.on }) };
            json!({
                "file": EFFECT, "id": id(&before["id"]), "name": a.name,
                "passes": [{
                    "constantshadervalues": values,
                    "id": id(&before["passes"][0]["id"]), "textures": [Value::Null, texture],
                }],
                "visible": visible,
            })
        }).collect();
        match layer.get_mut("effects").and_then(Value::as_array_mut) {
            // First of all, so that the motion moves them too
            Some(others) => drop(others.splice(0..0, effects)),
            None if !effects.is_empty() => layer["effects"] = effects.into(),
            None => {}
        }
        if layer.get("effects").and_then(Value::as_array).is_some_and(Vec::is_empty)
            && let Some(layer) = layer.as_object_mut()
        {
            layer.shift_remove("effects");
        }
        Ok(())
    }
}
