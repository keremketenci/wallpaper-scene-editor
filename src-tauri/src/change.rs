//! "Change automatically" in Wallpaper Engine, below "Remove character": another one after some
//! time or at every start. Off at first. `characters_change.js` does it, on the layer all characters are below.

use serde_json::{Map, Value, json};

use crate::choose::REMOVE;
use crate::project::{Version, Wallpaper, has_script, number_after, order};

const CHANGE_JS: &str = include_str!("scripts/characters_change.js");
/// The category of older versions of this program.
const OLD_GROUP: &str = "groupcharacterchange";
/// Whether and when, also followed by the number of a version: whether it takes part.
pub(crate) const CHANGE: &str = "characterchange";
const RANDOM: &str = "characterchangerandom";
/// Text and value, minutes if it is a number.
const TIMES: [(&str, &str); 7] = [
    ("Off", "off"), ("Every 10 minutes", "10"), ("Every 30 minutes", "30"), ("Every hour", "60"),
    ("Every 3 hours", "180"), ("Every day", "1440"), ("At every start", "start"),
];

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
        if !layers.is_empty() {
            // Also shows the chosen one, see `choose`
            let shown: Vec<Version> = layers.iter().map(|(v, _)| (*v).clone()).collect();
            let script = CHANGE_JS
                .replace("\r\n", "\n")
                .replace("%choices", &Self::choice_table(&shown).to_string())
                .replace("%s", &Value::Object(table).to_string());
            group["visible"] = json!({ "script": script, "value": true });
        } else if group.get("visible").is_some_and(|v| v.is_null() || has_script(v, CHANGE)) {
            // Version 1.8 and 1.9 left a null
            group["visible"] = true.into();
        }

        let Some(properties) = self.project["general"]["properties"].as_object_mut() else { return };
        let ours = |name: &str| name == OLD_GROUP || is_setting(name);
        let mut old = Map::new();
        for name in properties.keys().filter(|name| ours(name)).cloned().collect::<Vec<_>>() {
            old.extend(properties.shift_remove(&name).map(|p| (name, p)));
        }
        if !useful {
            return;
        }
        let at = properties.get(REMOVE).map_or(0, order) + 1;
        let next = properties.values().map(order).filter(|n| *n >= at).min();
        let end = at + 2 + layers.len() as i64;
        if let Some(next) = next.filter(|next| *next < end) {
            for (_, p) in properties.iter_mut().filter(|(_, p)| order(p) >= next) {
                p["order"] = (order(p) + end - next).into();
            }
        }

        let on = format!("{CHANGE}.value != 'off'");
        let options: Vec<Value> = TIMES.iter().map(|(text, value)| json!({ "label": text, "value": value })).collect();
        let mut all = vec![
            (CHANGE.to_owned(), json!({ "index": 0, "options": options, "text": "Change automatically", "type": "combo", "value": "off" })),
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
    fn the_settings_follow_the_characters() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::CharacterStage, None).unwrap();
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
        assert!(ours(&w).is_empty() && script(&mut w).is_some());

        let bob = add("Bob");
        let mut w = p.load().unwrap();
        assert_eq!(ours(&w), [CHANGE, RANDOM, "characterchange1", "characterchange2"]);
        let layers = |w: &Wallpaper, v: &Version| w.objects()[w.layer(v).unwrap()]["id"].clone();
        assert!(script(&mut w).unwrap().contains(&format!("\"2\":{}}}", layers(&w, &bob))));
        // Below the switch, above the lists
        let all = sorted(&w);
        let first: Vec<_> = all.iter().map(|(_, n)| n.as_str()).take(10).collect();
        assert_eq!(first, [
            "groupbackground", "backgroundcolor", "schemecolor", "groupcharacter", REMOVE, CHANGE, RANDOM, "characterchange1",
            "characterchange2", crate::choose::WHO,
        ]);
        let last = all.iter().position(|(_, n)| n == "characterchange2").unwrap();
        assert_eq!(all[last + 1].0, all[last].0 + 1);

        // What was chosen in the editor stays, and nothing moves with every change
        w.project["general"]["properties"][CHANGE]["value"] = "60".into();
        w.project["general"]["properties"]["characterchange1"]["value"] = false.into();
        write(&p.wallpaper().join("project.json"), &w.project).unwrap();
        p.change(&bob.key, Some("Robert"), None).unwrap();
        let w = p.load().unwrap();
        let settings = &w.project["general"]["properties"];
        assert_eq!((sorted(&w), &settings[CHANGE]["value"], &settings["characterchange1"]["value"]), (all, &json!("60"), &json!(false)));
        assert_eq!(settings["characterchange2"]["text"], "Robert");

        // Older versions had a category for them, after the one of the motion
        let mut old = p.load().unwrap();
        let properties = old.project["general"]["properties"].as_object_mut().unwrap();
        let mut names: Vec<_> = properties.keys().filter(|n| is_setting(n)).cloned().collect();
        names.sort_by_key(|n| order(&properties[n]));
        properties.insert("groupcharactermotion".into(), json!({ "order": 1000, "text": "Character Motion", "type": "group" }));
        properties.insert(OLD_GROUP.into(), json!({ "order": 1001, "text": "Change Automatically", "type": "group" }));
        for (n, name) in (1002..).zip(&names) {
            properties[name]["order"] = n.into();
        }
        write(&p.wallpaper().join("project.json"), &old.project).unwrap();
        p.change(&bob.key, Some("Robert"), None).unwrap();
        let old = p.load().unwrap();
        let names = |w: &Wallpaper| sorted(w).into_iter().map(|(_, n)| n).filter(|n| n != "groupcharactermotion").collect::<Vec<_>>();
        assert_eq!(names(&old), names(&w));
        assert_eq!(old.project["general"]["properties"][CHANGE]["value"], "60");

        // The settings that do nothing without a character are not shown then
        assert_eq!(settings[RANDOM]["condition"], "!removecharacter.value && characterchange.value != 'off'");
        assert_eq!(settings["mousereaction"]["condition"], "!removecharacter.value");

        // One alone has none, but it can still be removed
        p.remove(&bob.key).unwrap();
        let mut w = p.load().unwrap();
        assert!(ours(&w).is_empty() && script(&mut w).unwrap().contains("[\"pose_alice__original\",[\"1\"]]"));
    }
}
