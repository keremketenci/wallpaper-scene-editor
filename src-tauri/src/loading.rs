//! Only the character that is shown is loaded. Wallpaper Engine loads every layer of scene.json at
//! the start, also the hidden ones, and never gives their memory back. So the layers of the versions are
//! not among the layers there, but in the script `characters_change.js`, which creates and destroys them.
//! The rest of the program does not notice: they are put in their place when the file is read, and back into
//! the script when it is written.

use serde_json::{Map, Value, json};

use crate::project::{Wallpaper, has_script, is_character};

/// In the script: the layers of each version, by its number. In this program only the number of the
/// layer with the picture, as in the files of older versions.
const LAYERS: &str = "const LAYERS = ";
/// Wallpaper Engine looks for this text to find the files that belong to the wallpaper, and only then
/// they are published with it. The name must be written out in single quotes. It follows models and
/// materials to their textures, but fails with the name of a texture and ignores the one of an effect.
const ASSET: &str = "engine.registerAsset('";
/// So this material names the textures of the effects. Nothing is drawn with it.
pub(crate) const TEXTURES: &str = "materials/character_textures.json";
/// And this layer, which is never shown, has the effects.
const EFFECTS: &str = "Character Effects";

/// The table and the text before and after its line, without the list of files.
fn parts(script: &str) -> Option<(&str, Map<String, Value>, String)> {
    let (before, rest) = script.split_once(LAYERS)?;
    let (table, after) = rest.split_once('\n')?;
    let table = serde_json::from_str(table.trim_end().strip_suffix(';')?).ok()?;
    let after = after.split_inclusive('\n').filter(|line| !line.starts_with(ASSET)).collect();
    Some((before, table, after))
}

/// What the effects of a layer need: their files and their textures.
fn effects(layer: &Value) -> impl Iterator<Item = (&str, impl Iterator<Item = &str>)> {
    layer["effects"].as_array().into_iter().flatten().filter_map(|effect| {
        let passes = effect["passes"].as_array().into_iter().flatten();
        let textures = passes.filter_map(|p| p["textures"].as_array()).flatten().filter_map(Value::as_str);
        Some((effect["file"].as_str()?, textures))
    })
}

fn add(found: &mut Vec<String>, name: &str) {
    if !found.iter().any(|f| f == name) {
        found.push(name.to_owned());
    }
}

impl Wallpaper {
    /// The place of the layer with all characters below it, if its script loads them.
    fn loader(&self) -> Option<usize> {
        self.objects().iter().position(|o| has_script(&o["visible"], LAYERS))
    }

    /// Puts the layers from the script among the others, right in front of their group.
    pub(crate) fn unpack(&mut self) {
        let Some(at) = self.loader() else { return };
        let script = self.objects()[at]["visible"]["script"].as_str().unwrap_or_default().to_owned();
        let Some((before, table, after)) = parts(&script) else { return };
        if !table.values().any(Value::is_array) {
            return; // written by an older version of this program
        }
        let mut ids = Map::new();
        let mut layers = Vec::new();
        for (version, own) in table {
            let Value::Array(own) = own else { continue };
            ids.extend(own.first().map(|picture| (version, picture["id"].clone())));
            layers.extend(own);
        }
        let script = format!("{before}{LAYERS}{};\n{after}", Value::Object(ids));
        self.objects_mut()[at]["visible"]["script"] = script.into();
        self.objects_mut().splice(at + 1..at + 1, layers);
        self.objects_mut().retain(|o| o["name"] != EFFECTS);
    }

    /// The material that names the textures, `None` if there are none.
    pub(crate) fn textures(&self) -> Option<Value> {
        let mut names = Vec::new();
        for name in self.objects().iter().filter(|o| is_character(o)).flat_map(effects).flat_map(|(_, textures)| textures) {
            add(&mut names, name);
        }
        let pass = |name: &String| json!({
            "blending": "translucent", "cullmode": "nocull", "depthtest": "disabled", "depthwrite": "disabled",
            "shader": "genericimage4", "textures": [name],
        });
        (!names.is_empty()).then(|| json!({ "passes": names.iter().map(pass).collect::<Vec<_>>() }))
    }

    /// The scene as it is written to the file.
    pub(crate) fn packed(&self) -> Value {
        let mut w = Self { scene: self.scene.clone(), project: Value::Null };
        w.pack();
        w.enlarge();
        w.scene
    }

    fn pack(&mut self) {
        let Some(at) = self.loader() else { return };
        let script = self.objects()[at]["visible"]["script"].as_str().unwrap_or_default().to_owned();
        let Some((before, ids, after)) = parts(&script) else { return };
        let mut table: Map<String, Value> = ids.keys().map(|version| (version.clone(), Value::Array(Vec::new()))).collect();
        let version_of = |layer: &Value| {
            let shown = |version: &str| has_script(&layer["visible"], &format!("character === '{version}'"));
            ids.iter().find(|(version, id)| layer["id"] == **id || (is_character(layer) && shown(version))).map(|(v, _)| v.clone())
        };
        let (textures, first) = (self.textures().is_some(), self.top_id() + 1);
        let mut left = Vec::new();
        let mut place = None;
        let mut group = Value::Null;
        for (i, layer) in std::mem::take(self.objects_mut()).into_iter().enumerate() {
            if i == at {
                group = layer;
            } else if let Some(version) = version_of(&layer) {
                place.get_or_insert(left.len());
                let own = table[&version].as_array_mut().expect("made above");
                if layer["id"] == ids[&version] {
                    own.insert(0, layer);
                } else {
                    own.push(layer);
                }
            } else {
                left.push(layer);
            }
        }
        let (mut needed, mut used) = (Vec::new(), Vec::new());
        for layer in table.values().filter_map(Value::as_array).flatten() {
            add(&mut needed, layer["image"].as_str().unwrap_or_default());
            for (file, _) in effects(layer) {
                add(&mut used, file);
            }
        }
        if textures {
            needed.push(TEXTURES.to_owned());
        }
        let needed: String = needed.iter().map(|file| format!("{ASSET}{file}');\n")).collect();
        group["visible"]["script"] = format!("{before}{LAYERS}{};\n{needed}{after}", Value::Object(table)).into();
        // The script puts the pictures right in front of it
        let place = place.unwrap_or(at).min(left.len());
        left.insert(place, group);
        if !used.is_empty() {
            let ids = (first + 1..).step_by(2);
            let used: Vec<Value> = used.iter().zip(ids).map(|(file, id)| json!({
                "file": file, "id": id, "name": "", "passes": [{ "id": id + 1 }], "visible": true,
            })).collect();
            left.insert(place, json!({
                "angles": "0.00000 0.00000 0.00000", "effects": used, "id": first, "image": "models/util/solidlayer.json",
                "name": EFFECTS, "origin": "0.00000 0.00000 0.00000", "scale": "1.00000 1.00000 1.00000",
                "size": "2.00000 2.00000", "visible": false,
            }));
        }
        *self.objects_mut() = left;
    }
}

#[cfg(test)]
mod tests {
    use image::{GrayImage, RgbImage};

    use super::*;
    use crate::items::{self, Item};
    use crate::project::{NewVersion, Place, Project, read, write};
    use crate::templates::Start;

    #[test]
    fn the_characters_are_in_the_script_and_not_among_the_layers() {
        let top = tempfile::tempdir().unwrap();
        let root = top.path().join("one");
        Project::create(&root, "One", Start::CharacterStage, None).unwrap();
        let p = Project::open(&root).unwrap();
        let scene = || read(&p.wallpaper().join("scene.json")).unwrap();
        let names = |scene: &Value| -> Vec<String> {
            scene["objects"].as_array().unwrap().iter().map(|o| o["name"].as_str().unwrap().to_owned()).collect()
        };
        let nobody = names(&scene());
        assert_eq!(nobody[..3], ["Characters", "Audio Bars", "Heart"]);

        let source = top.path().join("picture.png");
        RgbImage::new(10, 20).save(&source).unwrap();
        let (plain, alpha) = (RgbImage::new(10, 20), GrayImage::from_pixel(10, 20, image::Luma([255])));
        for character in ["Alice", "Bob"] {
            let cigarette = Item { kind: items::CIGARETTE.into(), x: 5.0, y: 4.0, length: 3.0, angle: 90.0, thickness: 1.0, on: true };
            p.add(&NewVersion {
                character, pose: "Standing", version: "Original", label: character, source: &source,
                source_size: [10, 20], enlarged: None, plain: &plain, alpha: &alpha, crop: [0, 0, 10, 20],
                tip: None, items: vec![cigarette], limit: None, place: Place { x: 900.0, y: 500.0, scale: 2.0 },
            })
            .unwrap();
        }
        // The group is where the pictures are drawn: in front of the bars, the heart and the empty base of the clock
        let packed = scene();
        let mut expected = nobody.clone();
        expected[..4].rotate_left(1);
        assert_eq!(names(&packed), expected);
        let script = packed["objects"][3]["visible"]["script"].as_str().unwrap();
        for file in ["models/characters/alice/standing_original.json", "models/characters/bob/standing_original.json", "models/items/cigarette.json"] {
            assert_eq!(script.matches(&format!("\n{ASSET}{file}');\n")).count(), 1, "{file}");
        }

        // The effects are on a layer of their own and their textures in a material, no texture is named in the script
        let bob = p.versions().unwrap().into_iter().find(|v| v.key.starts_with("bob/")).unwrap();
        p.save_motion(&bob.key, crate::motion::tests::motion(), &GrayImage::from_pixel(10, 20, image::Luma([255]))).unwrap();
        let packed = scene();
        assert_eq!(names(&packed)[3..5], [EFFECTS, "Characters"]);
        assert_eq!(packed["objects"][3]["effects"][0]["file"], crate::motion::EFFECT);
        assert_eq!(packed["objects"][3]["visible"], false);
        let script = packed["objects"][4]["visible"]["script"].as_str().unwrap();
        assert!(script.contains(&format!("\n{ASSET}{TEXTURES}');\n")) && !script.contains(".tex'"));
        let textures = read(&p.wallpaper().join(TEXTURES)).unwrap();
        for pass in textures["passes"].as_array().unwrap() {
            let name = pass["textures"][0].as_str().unwrap();
            assert!(p.wallpaper().join(format!("materials/{name}.png")).exists(), "{name}");
        }
        assert!(textures.to_string().contains("characters/bob/standing_original_hair"));
        expected.insert(3, EFFECTS.into());

        // The program sees all of them, and nothing changes on the way there and back
        let w = p.load().unwrap();
        assert_eq!(names(&w.scene)[3..8], [
            "Characters", "alice/standing_original", "alice/standing_original_cigarette", "bob/standing_original", "bob/standing_original_cigarette",
        ]);
        assert!(!w.scene.to_string().contains(ASSET));
        assert_eq!(w.packed(), packed);
        // Older versions of the program wrote them among the layers
        write(&p.wallpaper().join("scene.json"), &w.scene).unwrap();
        let mut w = p.load().unwrap();
        assert_eq!(names(&w.scene).len(), nobody.len() + 4);
        p.save(&mut w).unwrap();
        assert_eq!(scene(), packed);

        let alice = p.versions().unwrap().into_iter().find(|v| v.key.starts_with("alice/")).unwrap();
        p.remove(&alice.key).unwrap();
        let left = scene().to_string();
        assert!(names(&scene()) == expected && !left.contains("alice") && left.contains("bob/standing_original.json');"));
    }
}
