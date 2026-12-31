//! Which picture is shown in Wallpaper Engine: "Remove character", "Character", "Version" and "Pose". Every
//! character has its own list of versions and every version its own list of poses, only the chosen one's are shown.
//! `characters_change.js` puts them together and shows the layer.

use std::path::Path;

use serde_json::{Map, Value, json};

use crate::accessories;
use crate::change;
use crate::motion;
use crate::project::{Version, Wallpaper, order};

/// "Character", its values are the names of the folders.
pub(crate) const WHO: &str = "charactername";
pub(crate) const REMOVE: &str = "removecharacter";
/// Up to version 1.14 one list with the numbers of all versions, and `none` for no character.
pub(crate) const OLD: &str = "character";
const POSE: &str = "pose_";
const VERSION: &str = "version_";

/// The folder names of the character, the pose and the version.
fn parts(v: &Version) -> [&str; 3] {
    let mut parts = v.key.split('/');
    [(); 3].map(|()| parts.next().unwrap_or(""))
}

/// Folder names have single dashes, a setting must not have any.
fn setting_name(parts: &[&str]) -> String {
    parts.join("__").replace('-', "_")
}

/// The versions of a character, its values are the names of the folders.
fn version_setting(v: &Version) -> String {
    format!("{VERSION}{}", setting_name(&parts(v)[..1]))
}

/// The poses that a character has in this version, its values are the numbers.
fn pose_setting(v: &Version) -> String {
    let [who, _, version] = parts(v);
    format!("{POSE}{}", setting_name(&[who, version]))
}

/// Up to version 2.2.0 the pose came first: a list with the poses of a character, and one with the versions of
/// each pose and their numbers.
fn old_settings(v: &Version) -> [String; 2] {
    let all = parts(v);
    [format!("{POSE}{}", setting_name(&all[..1])), format!("{VERSION}{}", setting_name(&all[..2]))]
}

fn same_character(a: &Version, b: &Version) -> bool {
    parts(a)[0] == parts(b)[0]
}

/// The same character in the same version, in any pose.
fn same_version(a: &Version, b: &Version) -> bool {
    same_character(a, b) && parts(a)[2] == parts(b)[2]
}

/// The condition of a setting that belongs to the version with this number: it is the chosen one.
pub(crate) fn when(versions: &[Version], id: &str) -> String {
    let Some(v) = versions.iter().find(|v| v.value() == id) else { return "false".into() };
    let mut all = vec![format!("{WHO}.value == '{}'", parts(v)[0])];
    if versions.iter().any(|o| same_character(o, v) && !same_version(o, v)) {
        all.push(format!("{}.value == '{}'", version_setting(v), parts(v)[2]));
    }
    if versions.iter().filter(|o| same_version(o, v)).count() > 1 {
        all.push(format!("{}.value == '{id}'", pose_setting(v)));
    }
    all.join(" && ")
}

/// Whether a condition has an "or" outside of its brackets.
fn either(condition: &str) -> bool {
    let outside = |before: &str| before.matches('(').count() == before.matches(')').count();
    condition.match_indices("||").any(|(at, _)| outside(&condition[..at]))
}

/// One of each, in the order of the versions.
fn first_of<'a>(versions: impl Iterator<Item = &'a Version>, same: fn(&Version, &Version) -> bool) -> Vec<&'a Version> {
    let mut found: Vec<&Version> = Vec::new();
    for v in versions {
        if !found.iter().any(|f| same(f, v)) {
            found.push(v);
        }
    }
    found
}

/// A list without its place and condition.
fn combo(text: &str, options: Vec<Value>, value: &str) -> Value {
    json!({ "index": 0, "options": options, "text": text, "type": "combo", "value": value })
}

impl Wallpaper {
    fn choice(&self, name: &str) -> &Value {
        &self.project["general"]["properties"][name]["value"]
    }

    /// Whether this is a wallpaper with characters, also of an older version of the program.
    pub(crate) fn has_characters(&self) -> bool {
        [WHO, OLD].iter().any(|name| self.project["general"]["properties"][*name]["options"].is_array())
    }

    /// Whether this version, with its number, can be chosen.
    pub(crate) fn lists(&self, v: &Version) -> bool {
        let [_, before] = old_settings(v);
        [&pose_setting(v), &before, OLD].iter().any(|name| {
            let options = self.project["general"]["properties"][*name]["options"].as_array();
            options.is_some_and(|all| all.iter().any(|o| o["value"] == v.value()))
        })
    }

    /// The version that is shown at first, the same way as in `characters_change.js`.
    pub(crate) fn chosen<'a>(&self, versions: &'a [Version]) -> Option<&'a Version> {
        if let Some(v) = versions.iter().find(|v| *self.choice(OLD) == v.value()) {
            return Some(v);
        }
        let who = versions.iter().find(|v| *self.choice(WHO) == parts(v)[0]).or(versions.first())?;
        let own = || versions.iter().filter(|v| same_character(v, who));
        // The number still finds it after the version got another name
        if let Some(version) = self.choice(&version_setting(who)).as_str() {
            let number = self.choice(&format!("{POSE}{}", setting_name(&[parts(who)[0], version])));
            let named = || own().find(|v| parts(v)[2] == version);
            return Some(own().find(|v| *number == v.value()).or_else(named).unwrap_or(who));
        }
        let mut before = own().filter(|v| *self.choice(&old_settings(v)[0]) == parts(v)[1]).peekable();
        let pose = before.peek().copied().unwrap_or(who);
        Some(before.find(|v| *self.choice(&old_settings(v)[1]) == v.value()).unwrap_or(pose))
    }

    /// The numbers of the versions that appear when their character is picked, one for each character.
    pub(crate) fn defaults(&self, versions: &[Version]) -> Vec<String> {
        let characters = first_of(versions.iter(), same_character);
        let first = |who: &Version| {
            let own: Vec<Version> = versions.iter().filter(|v| same_character(v, who)).cloned().collect();
            self.chosen(&own).map(Version::value)
        };
        characters.into_iter().filter_map(first).collect()
    }

    /// The number of the version that appears when the character of `v` is picked.
    pub(crate) fn shown_for(&self, versions: &[Version], v: &Version) -> Option<String> {
        let own: Vec<Version> = versions.iter().filter(|other| same_character(other, v)).cloned().collect();
        self.chosen(&own).map(Version::value)
    }

    /// The number of the version that is shown when the wallpaper is used for the first time.
    pub(crate) fn shown_at_start(&self, versions: &[Version]) -> Option<String> {
        self.chosen(versions).map(Version::value)
    }

    /// Whether it is the one for its character, and the one at the start.
    pub(crate) fn shown_first(&self, versions: &[Version], v: &Version) -> [bool; 2] {
        [self.shown_for(versions, v), self.shown_at_start(versions)].map(|n| n == Some(v.value()))
    }

    /// Shows this version when its character is picked, with `start` also this character when the wallpaper
    /// is used for the first time.
    pub(crate) fn make_default(&mut self, versions: &[Version], v: &Version, start: bool) {
        // An older wallpaper has one list for all
        self.choices(versions);
        let mut values = vec![(version_setting(v), json!(parts(v)[2])), (pose_setting(v), json!(v.value()))];
        if start {
            values.extend([(WHO.to_owned(), json!(parts(v)[0])), (REMOVE.to_owned(), json!(false))]);
        }
        for (name, value) in values {
            self.project["general"]["properties"][name]["value"] = value;
        }
    }

    /// For the script: the setting with the versions of every character, and for each version the setting with its
    /// poses and their numbers.
    pub(crate) fn choice_table(versions: &[Version]) -> Value {
        let mut table = Map::new();
        for v in versions {
            let [who, _, version] = parts(v);
            let entry = table.entry(who).or_insert_with(|| json!([version_setting(v), {}]));
            let list = &mut entry[1][version];
            if list.is_null() {
                *list = json!([pose_setting(v), []]);
            }
            list[1].as_array_mut().expect("made above").push(v.value().into());
        }
        table.into()
    }

    /// Makes the lists new. What was chosen in the editor stays if it is still there. Then only the layer of
    /// the version that is shown at first is visible, the script does the rest.
    pub(crate) fn choices(&mut self, versions: &[Version]) {
        let chosen = self.chosen(versions).cloned();
        let old = self.choice(OLD).as_str().map(str::to_owned);
        let removed = old.as_deref() == Some("none") || *self.choice(REMOVE) == true;
        let option = |label: &str, value: String| json!({ "label": label, "value": value });
        let who = |v: &Version| parts(v)[0].to_owned();
        let version = |v: &Version| parts(v)[2].to_owned();

        let characters = first_of(versions.iter(), same_character);
        let options = characters.iter().map(|v| option(&v.info.character, who(v))).collect();
        let value = chosen.as_ref().map_or_else(String::new, who);
        let mut lists = vec![(REMOVE.to_owned(), 0, json!({ "index": 0, "text": "Remove character", "type": "bool", "value": removed }))];
        lists.push((WHO.to_owned(), 1, combo("Character", options, &value)));
        for first in &characters {
            let own: Vec<Version> = versions.iter().filter(|v| same_character(v, first)).cloned().collect();
            let now = self.chosen(&own).unwrap_or(first);
            let names = first_of(own.iter(), same_version);
            let options = names.iter().map(|v| option(&v.info.version, version(v))).collect();
            let mut list = combo("Version", options, &version(now));
            let here = format!("{WHO}.value == '{}'", who(first));
            list["condition"] = here.clone().into();
            lists.push((version_setting(first), 2, list));
            for of in &names {
                let name = pose_setting(of);
                let all: Vec<&Version> = own.iter().filter(|v| same_version(v, of)).collect();
                let options = all.iter().map(|v| option(&v.info.pose, v.value())).collect();
                let before = all.iter().find(|v| *self.choice(&name) == v.value());
                let value = if same_version(now, of) { now } else { before.unwrap_or(of) };
                let mut list = combo("Pose", options, &value.value());
                list["condition"] = match names.len() {
                    1 => here.clone(),
                    _ => format!("{here} && {}.value == '{}'", version_setting(of), version(of)),
                }
                .into();
                lists.push((name, 3, list));
            }
        }

        for v in versions {
            if let Some(layer) = self.layer(v) {
                let shown = !removed && chosen.as_ref().is_some_and(|c| c.key == v.key);
                self.objects_mut()[layer]["visible"] = shown.into();
            }
        }
        let Some(properties) = self.project["general"]["properties"].as_object_mut() else { return };
        let start = [REMOVE, WHO, OLD].iter().find_map(|name| properties.get(*name)).map_or(0, order);
        if !properties.contains_key(REMOVE) {
            for (_, p) in properties.iter_mut().filter(|(_, p)| order(p) > start) {
                p["order"] = (order(p) + 3).into();
            }
        }
        if properties.shift_remove(OLD).is_some() {
            // Conditions with a number in the old list
            for setting in properties.values_mut() {
                let Some(text) = setting["condition"].as_str().filter(|c| c.contains(OLD)) else { continue };
                let mut text = text.replace(&format!("{OLD}.value != 'none'"), &format!("!{REMOVE}.value"));
                text = text.replace(&format!("{OLD}.value == 'none'"), &format!("{REMOVE}.value"));
                for v in versions {
                    let (id, new) = (v.value(), when(versions, &v.value()));
                    text = text.replace(&format!("{OLD}.value == '{id}'"), &format!("({new})"));
                    text = text.replace(&format!("{OLD}.value != '{id}'"), &format!("!({new})"));
                }
                setting["condition"] = text.into();
            }
        }
        // Conditions with the lists from when the pose came first
        let one_of = |same: &dyn Fn(&Version) -> bool| -> String {
            let all: Vec<_> = versions.iter().filter(|v| same(v)).map(|v| format!("({})", when(versions, &v.value()))).collect();
            format!("({})", all.join(" || "))
        };
        for v in versions {
            let [poses, numbers] = old_settings(v);
            let old = [
                (poses, parts(v)[1].to_owned(), one_of(&|o| parts(o)[..2] == parts(v)[..2])),
                (numbers, v.value(), one_of(&|o| o.key == v.key)),
            ];
            for (name, value, new) in &old {
                for setting in properties.values_mut() {
                    let Some(text) = setting["condition"].as_str().filter(|c| c.contains(name.as_str())) else { continue };
                    let text = text.replace(&format!("{name}.value == '{value}'"), new);
                    setting["condition"] = text.replace(&format!("{name}.value != '{value}'"), &format!("!{new}")).into();
                }
            }
        }
        properties.retain(|name, _| ![POSE, VERSION].iter().any(|start| name.starts_with(start)));
        // What changes automatically is between the switch and the lists, see `change`
        let who = if properties.contains_key(REMOVE) { properties.get(WHO).map_or(start + 1, order) } else { start + 1 };
        for (name, below, mut list) in lists {
            list["order"] = if name == REMOVE { start } else { who - 1 + below }.into();
            properties.insert(name, list);
        }
    }

    /// Where the settings of the characters start: after the lists.
    pub(crate) fn last_choice(properties: &Map<String, Value>) -> i64 {
        properties.get(WHO).map_or(0, order) + 2
    }

    /// Hides the settings that do nothing while the character is removed.
    pub(crate) fn nobody(&mut self) {
        let Some(properties) = self.project["general"]["properties"].as_object_mut() else { return };
        let ours = |name: &str| {
            let others = [WHO, accessories::HEADING, "cigarette", "cigarettesmoke", "mousereaction", "mousereactionstrength", "mousereactionspeed"];
            others.contains(&name) || motion::is_setting(name) || change::is_setting(name)
        };
        let someone = format!("!{REMOVE}.value");
        for (name, setting) in properties.iter_mut() {
            let old = setting["condition"].as_str().unwrap_or("");
            if old.contains(&someone) || !(ours(name) || old.contains(WHO)) {
                continue;
            }
            let new = match old {
                "" => someone.clone(),
                old if either(old) => format!("{someone} && ({old})"),
                old => format!("{someone} && {old}"),
            };
            setting["condition"] = new.into();
        }
    }
}

/// The picture of a layer.
pub(crate) fn shows_picture(layer: &Value, asset: &str) -> bool {
    layer["image"].as_str().is_some_and(|image| Path::new(image) == Path::new(&format!("models/{asset}.json")))
}

#[cfg(test)]
mod tests {
    use image::{GrayImage, RgbImage};

    use super::*;
    use crate::project::{NewVersion, Place, Project, write};
    use crate::templates::Start;

    #[test]
    fn three_lists_choose_a_picture() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::CharacterStage, None).unwrap();
        let p = Project::open(&root).unwrap();
        let source = top.path().join("picture.png");
        RgbImage::new(10, 20).save(&source).unwrap();
        let (plain, alpha) = (RgbImage::new(10, 20), GrayImage::from_pixel(10, 20, image::Luma([255])));
        let add = |character: &str, pose: &str, version: &str| {
            p.add(&NewVersion {
                character, pose, version, label: &format!("{character} {pose} {version}"), source: &source,
                source_size: [10, 20], enlarged: None, plain: &plain, alpha: &alpha, crop: [0, 0, 10, 20],
                tip: None, items: Vec::new(), limit: None, place: Place { x: 900.0, y: 500.0, scale: 2.0 },
            })
            .unwrap()
        };
        let settings = || p.load().unwrap().project["general"]["properties"].clone();
        let list = |name: &str| -> (String, String) {
            let all = settings();
            let options = all[name]["options"].as_array().unwrap();
            let short: Vec<_> = options.iter().map(|o| format!("{}={}", o["label"].as_str().unwrap(), o["value"].as_str().unwrap())).collect();
            (short.join(","), all[name]["value"].as_str().unwrap().to_owned())
        };
        let shown = || -> Vec<String> {
            let w = p.load().unwrap();
            w.objects().iter().filter(|o| o["visible"] == true && o["image"].is_string()).filter_map(|o| Some(o["name"].as_str()?.to_owned())).filter(|n| n.contains('/')).collect()
        };

        add("Lara Croft", "Standing", "Original");
        assert_eq!(settings()["characterposx1"]["condition"], "!removecharacter.value && charactername.value == 'lara-croft'");
        add("Lara Croft", "On her knees", "Original");
        add("Lara Croft", "Standing", "Red dress");
        add("Bob", "Standing", "Original");
        assert_eq!(list(WHO), ("Bob=bob,Lara Croft=lara-croft".into(), "lara-croft".into()));
        assert_eq!(list("version_lara_croft"), ("Original=original,Red dress=red-dress".into(), "original".into()));
        assert_eq!(list("pose_lara_croft__original"), ("Standing=1,On her knees=2".into(), "1".into()));
        assert_eq!(list("pose_lara_croft__red_dress"), ("Standing=3".into(), "3".into()));
        assert_eq!(shown(), ["lara-croft/standing_original"]);
        let here = "!removecharacter.value && charactername.value == 'lara-croft'";
        assert_eq!(settings()["version_lara_croft"]["condition"], here);
        assert_eq!(settings()["pose_lara_croft__red_dress"]["condition"], format!("{here} && version_lara_croft.value == 'red-dress'"));
        assert_eq!(settings()["characterposx2"]["condition"], format!("{here} && version_lara_croft.value == 'original' && pose_lara_croft__original.value == '2'"));
        assert_eq!(settings()["characterposx3"]["condition"], format!("{here} && version_lara_croft.value == 'red-dress'"));
        let places = ["charactername", "version_lara_croft", "pose_lara_croft__original", "characterposx1"].map(|name| order(&settings()[name]));
        assert!(places.is_sorted_by(|a, b| a < b), "{places:?}");

        // What was chosen in the editor stays with every change
        let mut w = p.load().unwrap();
        w.project["general"]["properties"]["version_lara_croft"]["value"] = "red-dress".into();
        w.project["general"]["properties"][REMOVE]["value"] = true.into();
        p.save(&mut w).unwrap();
        assert!(shown().is_empty());
        w.project["general"]["properties"][REMOVE]["value"] = false.into();
        p.save(&mut w).unwrap();
        assert_eq!((shown(), list("version_lara_croft").1), (vec!["lara-croft/standing_red-dress".to_owned()], "red-dress".into()));
        let now = settings();

        // The default character, and the version each one starts with
        let versions = p.versions().unwrap();
        let defaults = || {
            let w = p.load().unwrap();
            (w.chosen(&versions).map(Version::value).unwrap(), w.defaults(&versions))
        };
        assert_eq!(defaults(), ("3".into(), vec!["4".to_owned(), "3".to_owned()]));
        p.make_default("lara-croft/on-her-knees/original", false).unwrap();
        assert_eq!(defaults(), ("2".into(), vec!["4".to_owned(), "2".to_owned()]));
        assert_eq!((list("version_lara_croft").1, list("pose_lara_croft__original").1), ("original".into(), "2".into()));
        p.make_default("bob/standing/original", true).unwrap();
        assert_eq!((defaults(), shown()), (("4".into(), vec!["4".to_owned(), "2".to_owned()]), vec!["bob/standing_original".to_owned()]));
        p.make_default("lara-croft/standing/original", false).unwrap();
        assert_eq!((defaults(), shown()), (("4".into(), vec!["4".to_owned(), "1".to_owned()]), vec!["bob/standing_original".to_owned()]));
        p.make_default("lara-croft/standing/red-dress", true).unwrap();
        assert_eq!(settings(), now);

        // Up to version 2.2.0 the pose came first
        let sorted = |all: &Value| {
            let mut names: Vec<_> = all.as_object().unwrap().iter().map(|(name, s)| (order(s), name.clone())).collect();
            names.sort();
            names
        };
        for (pose, standing, character, first) in [
            ("standing", "3", "lara-croft", "3"), ("standing", "1", "lara-croft", "1"),
            ("on-her-knees", "3", "lara-croft", "2"), ("on-her-knees", "1", "bob", "4"),
        ] {
            let mut w = p.load().unwrap();
            let properties = w.project["general"]["properties"].as_object_mut().unwrap();
            properties.retain(|name, _| !name.starts_with(POSE) && !name.starts_with(VERSION));
            properties[WHO]["value"] = character.into();
            let at = order(&properties[WHO]);
            for (name, below, value) in [
                ("pose_bob", 1, "standing"), ("pose_lara_croft", 1, pose), ("version_bob__standing", 2, "4"),
                ("version_lara_croft__standing", 2, standing), ("version_lara_croft__on_her_knees", 2, "2"),
            ] {
                properties.insert(name.into(), json!({ "index": 0, "options": [{ "label": "", "value": value }], "order": at + below, "type": "combo", "value": value }));
            }
            // Written in the editor
            properties["mousetrailcolor"]["condition"] = "mousetrail.value && pose_lara_croft.value != 'standing' && version_lara_croft__standing.value == '3'".into();
            write(&p.wallpaper().join("project.json"), &w.project).unwrap();
            let mut w = p.load().unwrap();
            let versions = p.versions().unwrap();
            let lara = if pose == "standing" { standing } else { "2" };
            let expected = (Some(first.to_owned()), vec!["4".to_owned(), lara.to_owned()]);
            assert_eq!((w.shown_at_start(&versions), w.defaults(&versions)), expected);
            p.save(&mut w).unwrap();
            let w = p.load().unwrap();
            assert_eq!((w.shown_at_start(&versions), w.defaults(&versions)), expected);
            let new = settings();
            assert_eq!(sorted(&new), sorted(&now));
            for name in now.as_object().unwrap().keys().filter(|name| *name != "mousetrailcolor") {
                assert_eq!(new[name]["condition"], now[name]["condition"], "{name}");
            }
            let who = "charactername.value == 'lara-croft' && version_lara_croft.value";
            let original = format!("{who} == 'original' && pose_lara_croft__original.value");
            let red = format!("({who} == 'red-dress')");
            assert_eq!(
                new["mousetrailcolor"]["condition"],
                format!("!removecharacter.value && mousetrail.value && !(({original} == '1') || {red}) && ({red})"),
            );
        }
        let mut w = p.load().unwrap();
        w.project["general"]["properties"]["mousetrailcolor"]["condition"] = now["mousetrailcolor"]["condition"].clone();
        write(&p.wallpaper().join("project.json"), &w.project).unwrap();
        p.make_default("lara-croft/standing/original", false).unwrap();
        p.make_default("lara-croft/standing/red-dress", true).unwrap();
        assert_eq!(settings(), now);

        // With another name it is still the default
        p.rename("lara-croft/standing/red-dress", "Blue dress", None).unwrap();
        assert_eq!((list("version_lara_croft").1, shown()), ("blue-dress".into(), vec!["lara-croft/standing_blue-dress".to_owned()]));
        p.rename("lara-croft/standing/blue-dress", "Red dress", None).unwrap();
        assert_eq!(settings()["version_lara_croft"], now["version_lara_croft"]);

        // The one list of older versions, bound to the layers
        let versions = p.versions().unwrap();
        for (value, removed) in [("3", false), ("none", true)] {
            let mut w = p.load().unwrap();
            let layers: Vec<usize> = versions.iter().map(|v| w.layer(v).unwrap()).collect();
            for (v, layer) in versions.iter().zip(layers) {
                w.objects_mut()[layer]["visible"] = json!({ "user": { "condition": v.value(), "name": OLD }, "value": false });
            }
            let properties = w.project["general"]["properties"].as_object_mut().unwrap();
            properties.retain(|name, _| ![REMOVE, WHO].contains(&name.as_str()) && !name.starts_with(POSE) && !name.starts_with(VERSION));
            properties.insert(OLD.into(), json!({ "index": 0, "options": [], "order": 104, "text": "Character", "type": "combo", "value": value }));
            properties["mousereaction"]["condition"] = "character.value != 'none'".into();
            properties["mousetrailcolor"]["condition"] = "mousetrail.value && character.value != '4'".into();
            write(&p.wallpaper().join("scene.json"), &w.scene).unwrap();
            write(&p.wallpaper().join("project.json"), &w.project).unwrap();
            let mut w = p.load().unwrap();
            assert_eq!(w.chosen(&versions).map(Version::value), Some(if removed { "4" } else { "3" }.to_owned()));
            p.save(&mut w).unwrap();
            let mut new = settings();
            assert_eq!(new["mousetrailcolor"]["condition"], "!removecharacter.value && mousetrail.value && !(charactername.value == 'bob')");
            new["mousetrailcolor"]["condition"] = now["mousetrailcolor"]["condition"].clone();
            assert_eq!(new[REMOVE]["value"], removed);
            if !removed {
                let names = |all: &Value| sorted(all).into_iter().map(|(_, name)| name).collect::<Vec<_>>();
                assert_eq!(names(&new), names(&now));
                for (name, setting) in new.as_object_mut().unwrap() {
                    setting["order"] = now[name]["order"].clone();
                }
                assert_eq!(new, now);
                assert_eq!(shown(), ["lara-croft/standing_red-dress"]);
            } else {
                assert!(shown().is_empty());
            }
        }
    }
}
