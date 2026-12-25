//! The accessories in the wallpaper: an effect for each one, and its switch in Wallpaper Engine.

use std::fs;

use image::DynamicImage;
use serde_json::{Value, json};

use super::{Accessory, Compared, Cut};
use crate::motion::{VERTEX, make_room, put_effect_files};
use crate::problem::{At, Problem, Result};
use crate::project::{Project, Version, Wallpaper, order};

pub(crate) const EFFECT: &str = "effects/accessory/effect.json";
const FRAGMENT: &str = include_str!("accessory.frag");
const GROUP: &str = "groupaccessories";
/// Its picture, followed by its number.
const ASSET: &str = "_accessory-";

/// Its switch in Wallpaper Engine.
pub(crate) fn setting(v: &Version, id: u32) -> String {
    format!("accessory{}_{id}", v.info.id)
}

fn is_setting(name: &str) -> bool {
    let numbers = name.strip_prefix("accessory").and_then(|n| n.split_once('_'));
    let number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    numbers.is_some_and(|(version, id)| number(version) && number(id))
}

fn asset(v: &Version, id: u32) -> String {
    format!("{}{ASSET}{id}", v.asset())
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
            let mut all = v.info.accessories.clone();
            all.push(Accessory {
                id, name: name.to_owned(), on, area: cut.area, moved: [0.0; 2], scale: 1.0, drawn: cut.without.is_some(),
            });
            self.set_accessories(key, all)
        };
        let done = store();
        if done.is_err() {
            files.iter().for_each(|f| drop(fs::remove_file(f)));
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
            for a in v.info.accessories.iter().filter(|a| old.iter().find(|o| o.id == a.id).is_none_or(|o| o.on != a.on)) {
                let properties = w.project["general"]["properties"].as_object_mut();
                if let Some(switch) = properties.and_then(|p| p.get_mut(&setting(&v, a.id))) {
                    switch["value"] = a.on.into();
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

impl Compared {
    /// A picture of the chosen part has to be as large as the first picture.
    pub fn fits(&self, chosen: &image::GrayImage) -> bool {
        chosen.dimensions() == self.picture.dimensions()
    }
}

impl Wallpaper {
    /// Gives every version the effects for what it wears, and shows the switches of the chosen one.
    pub(crate) fn accessories(&mut self, versions: &[Version]) -> Result<()> {
        let mut switches = Vec::new();
        for v in versions {
            let Some(layer) = self.layer(v) else { continue };
            self.put_accessory_effects(layer, v)?;
            switches.extend(v.info.accessories.iter().map(|a| (setting(v, a.id), v, a)));
        }
        let Some(properties) = self.project["general"]["properties"].as_object_mut() else { return Ok(()) };
        properties.retain(|name, _| !is_setting(name) || switches.iter().any(|(own, ..)| own == name));
        if switches.is_empty() {
            properties.shift_remove(GROUP);
            return Ok(());
        }
        if !properties.contains_key(GROUP) {
            // Before the next category after the one with the characters and the cigarette
            let start = properties.get("groupcigarette").or(properties.get("character")).map_or(0, order);
            let next = properties.values().filter(|p| p["type"] == "group").map(order).filter(|n| *n > start).min();
            let at = next.unwrap_or_else(|| properties.values().map(order).max().unwrap_or(start) + 1);
            make_room(properties, at);
            properties.insert(GROUP.into(), json!({
                "index": 0, "open": false, "order": at, "text": "Accessories", "type": "group", "value": "",
            }));
        }
        let mut before = order(&properties[GROUP]);
        for (name, v, a) in switches {
            if !properties.contains_key(&name) {
                make_room(properties, before + 1);
                properties.insert(name.clone(), json!({
                    "condition": format!("character.value == '{}'", v.value()), "index": 0, "order": before + 1, "text": "",
                    "type": "bool", "value": a.on,
                }));
            }
            properties[&name]["text"] = a.name.clone().into();
            before = order(&properties[&name]);
        }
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
        let effects: Vec<Value> = v.info.accessories.iter().map(|a| {
            let texture = asset(v, a.id);
            let before = old.iter().find(|e| e["passes"][0]["textures"][1] == texture.as_str()).cloned().unwrap_or_default();
            let place = a.place().map(|n| format!("{n:.5}")).join(" ");
            let [w, h] = v.info.size.map(f64::from);
            json!({
                "file": EFFECT, "id": id(&before["id"]), "name": a.name,
                "passes": [{
                    "constantshadervalues": { "size": format!("{w:.5} {h:.5}"), "room": room, "place": place },
                    "id": id(&before["passes"][0]["id"]), "textures": [Value::Null, texture],
                }],
                "visible": { "user": setting(v, a.id), "value": a.on },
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
