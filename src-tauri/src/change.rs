//! The category "Change Automatically" in Wallpaper Engine: another character after some time or at
//! every start. Off at first. `characters_change.js` does it, on the layer all characters are below.

use serde_json::{Map, Value, json};

use crate::project::{Version, Wallpaper, has_script, number_after, order};

const CHANGE_JS: &str = include_str!("scripts/characters_change.js");
const GROUP: &str = "groupcharacterchange";
/// Whether and when, also followed by the number of a version: whether it takes part.
pub(crate) const CHANGE: &str = "characterchange";
const RANDOM: &str = "characterchangerandom";
/// Text and value, minutes if it is a number.
const TIMES: [(&str, &str); 7] = [
    ("Off", "off"), ("Every 10 minutes", "10"), ("Every 30 minutes", "30"), ("Every hour", "60"),
    ("Every 3 hours", "180"), ("Every day", "1440"), ("At every start", "start"),
];

/// Every setting of the category, not the category itself.
pub(crate) fn is_setting(name: &str) -> bool {
    [CHANGE, RANDOM].contains(&name) || number_after(CHANGE, name).is_some()
}

/// Added to the condition of a setting that also matters for a character shown by itself.
pub(crate) fn or_changing(condition: &str) -> String {
    format!("({condition} || {CHANGE}.value != 'off')")
}

impl Wallpaper {
    /// Needs at least two characters with a layer. What was chosen in the editor stays.
    pub(crate) fn changes(&mut self, versions: &[Version]) {
        let layers: Vec<(&Version, Value)> = versions
            .iter()
            .filter_map(|v| Some((v, self.objects()[self.layer(v)?]["id"].clone())))
            .collect();
        let useful = layers.len() > 1;
        let table: Map<String, Value> = layers.iter().map(|(v, id)| (v.value(), id.clone())).collect();
        let Some(group) = self.group_mut() else { return };
        if useful {
            let script = CHANGE_JS.replace("\r\n", "\n").replace("%s", &Value::Object(table).to_string());
            group["visible"] = json!({ "script": script, "value": true });
        } else if group.get("visible").is_some_and(|v| v.is_null() || has_script(v, "characterchange")) {
            // Version 1.8 and 1.9 left a null
            group["visible"] = true.into();
        }

        let Some(properties) = self.project["general"]["properties"].as_object_mut() else { return };
        let ours = |name: &str| name == GROUP || is_setting(name);
        let mut old = Map::new();
        for name in properties.keys().filter(|name| ours(name)).cloned().collect::<Vec<_>>() {
            old.extend(properties.shift_remove(&name).map(|p| (name, p)));
        }
        if !useful {
            return;
        }
        // The last category that belongs to the characters
        let before = ["groupcharactermotion", "groupcigarette", "character"].iter().find_map(|name| properties.get(*name));
        let before = before.map_or(0, order);
        let next = properties.values().filter(|p| p["type"] == "group").map(order).filter(|n| *n > before).min();
        let at = properties.values().map(order).filter(|n| next.is_none_or(|next| *n < next)).max().unwrap_or(before) + 1;
        let end = at + 3 + layers.len() as i64;
        if let Some(next) = next.filter(|next| *next < end) {
            for (_, p) in properties.iter_mut().filter(|(_, p)| order(p) >= next) {
                p["order"] = (order(p) + end - next).into();
            }
        }

        let on = format!("{CHANGE}.value != 'off'");
        let options: Vec<Value> = TIMES.iter().map(|(text, value)| json!({ "label": text, "value": value })).collect();
        let mut all = vec![
            (GROUP.to_owned(), json!({ "index": 0, "open": false, "text": "Change Automatically", "type": "group", "value": "" })),
            (CHANGE.to_owned(), json!({ "index": 0, "options": options, "text": "Another character", "type": "combo", "value": "off" })),
            (RANDOM.to_owned(), json!({ "condition": on, "index": 0, "text": "Random order", "type": "bool", "value": true })),
        ];
        for (v, _) in &layers {
            let setting = json!({ "condition": on, "index": 0, "text": v.info.label, "type": "bool", "value": true });
            all.push((format!("{CHANGE}{}", v.value()), setting));
        }
        for (i, (name, mut setting)) in all.into_iter().enumerate() {
            if let Some(value) = old.get(&name).map(|p| &p["value"]).filter(|v| !v.is_null()) {
                setting["value"] = value.clone();
            }
            setting["order"] = (at + i as i64).into();
            properties.insert(name, setting);
        }
    }
}

#[cfg(test)]
mod tests {
    use image::{GrayImage, RgbImage};

    use super::*;
    use crate::project::{NewVersion, Place, Project, write};
    use crate::templates::Start;

    #[test]
    fn the_category_follows_the_characters() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::CharacterStage).unwrap();
        let p = Project::open(&root).unwrap();
        let source = top.path().join("picture.png");
        RgbImage::new(10, 20).save(&source).unwrap();
        let (plain, alpha) = (RgbImage::new(10, 20), GrayImage::from_pixel(10, 20, image::Luma([255])));
        let add = |character: &str| {
            p.add(&NewVersion {
                character, pose: "Standing", version: "Original", label: character, source: &source,
                source_size: [10, 20], enlarged: None, plain: &plain, alpha: &alpha, crop: [0, 0, 10, 20],
                tip: None, items: Vec::new(), limit: None, place: Place { x: 900.0, y: 500.0, scale: 2.0 },
            })
            .unwrap()
        };
        let sorted = |w: &Wallpaper| {
            let all = w.project["general"]["properties"].as_object().unwrap();
            let mut all: Vec<_> = all.iter().map(|(name, p)| (order(p), name.clone())).collect();
            all.sort();
            all
        };
        let ours = |w: &Wallpaper| sorted(w).into_iter().map(|(_, n)| n).filter(|n| n.contains(CHANGE)).collect::<Vec<_>>();
        let script = |w: &mut Wallpaper| w.group_mut().unwrap()["visible"]["script"].as_str().map(str::to_owned);

        // One character alone cannot change
        add("Alice");
        let mut w = p.load().unwrap();
        assert!(ours(&w).is_empty() && script(&mut w).is_none());

        let bob = add("Bob");
        let mut w = p.load().unwrap();
        assert_eq!(ours(&w), [GROUP, CHANGE, RANDOM, "characterchange1", "characterchange2"]);
        let layers = |w: &Wallpaper, v: &Version| w.objects()[w.layer(v).unwrap()]["id"].clone();
        assert!(script(&mut w).unwrap().contains(&format!("\"2\":{}}}", layers(&w, &bob))));
        // The category ends where the next one starts
        let all = sorted(&w);
        let last = all.iter().position(|(_, n)| n == "characterchange2").unwrap();
        assert!(all[last + 1].1.starts_with("group") && all[last + 1].0 == all[last].0 + 1);

        // What was chosen in the editor stays, and nothing moves with every change
        w.project["general"]["properties"][CHANGE]["value"] = "60".into();
        w.project["general"]["properties"]["characterchange1"]["value"] = false.into();
        write(&p.wallpaper().join("project.json"), &w.project).unwrap();
        p.change(&bob.key, Some("Robert"), None).unwrap();
        let w = p.load().unwrap();
        let settings = &w.project["general"]["properties"];
        assert_eq!((sorted(&w), &settings[CHANGE]["value"], &settings["characterchange1"]["value"]), (all, &json!("60"), &json!(false)));
        assert_eq!(settings["characterchange2"]["text"], "Robert");

        // "No character" is the last one in the list, once, and no character of its own
        let values = |w: &Wallpaper| -> Vec<Value> {
            let options = w.project["general"]["properties"]["character"]["options"].as_array().unwrap();
            options.iter().map(|o| o["value"].clone()).collect()
        };
        let mut w = p.load().unwrap();
        assert_eq!(values(&w), ["1", "2", "none"]);
        assert_eq!(w.project["general"]["properties"]["character"]["value"], "1");
        assert_eq!(w.project["general"]["properties"][RANDOM]["condition"], "character.value != 'none' && characterchange.value != 'off'");
        assert_eq!(w.project["general"]["properties"]["mousereaction"]["condition"], "character.value != 'none'");
        // It can be what is shown at first
        w.project["general"]["properties"]["character"]["value"] = "none".into();
        p.save(&mut w).unwrap();
        let carol = add("Carol");
        let w = p.load().unwrap();
        assert_eq!(values(&w), ["1", "2", "3", "none"]);
        assert_eq!(w.project["general"]["properties"]["character"]["value"], "none");
        assert_eq!(w.project["general"]["properties"]["mousereaction"]["condition"], "character.value != 'none'");
        p.remove(&carol.key).unwrap();
        assert_eq!(values(&p.load().unwrap()), ["1", "2", "none"]);

        p.remove(&bob.key).unwrap();
        let mut w = p.load().unwrap();
        assert!(ours(&w).is_empty() && script(&mut w).is_none());
    }
}
