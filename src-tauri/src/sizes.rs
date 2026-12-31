//! The size of the scene. It only matters for the Workshop: Wallpaper Engine names a wallpaper after it, and its
//! filters for 2560x1440 and 3840x2160 only find a scene of that size. The pictures are sharp at every size.
//!
//! So a larger scene is the one for 1920x1080 in a group that is enlarged, and it looks the same. The scripts keep
//! counting in 1920x1080. The rest of the program does not notice: that is taken out when the file is read and put in
//! again when it is written. Only the group stays, so the size is known.

use serde_json::{Value, json};

use crate::problem::{Problem, Result};
use crate::project::Wallpaper;

pub type Size = [u32; 2];
pub const NORMAL: Size = [1920, 1080];
/// All sizes that can be chosen, with the end of the folder of a copy.
pub const SIZES: [(Size, &str); 3] = [(NORMAL, "1k"), ([2560, 1440], "2k"), ([3840, 2160], "4k")];

/// The group, with a number far above those of the layers. `update_sizes.py` of Character Stage makes the same one.
const GROUP: u64 = 9000;
const NAME: &str = "Screen";
const STRICT: &str = "'use strict';\n";
const HEAD: &str = "\
// The scene was made for 1920x1080. Everything is in a group that is enlarged, and the scripts keep
// counting in 1920x1080
const SCENE = { x: 1920, y: 1080 }, ENLARGED = @;
function mouseInScene() {
	const at = input.cursorWorldPosition;
	return { x: at.x / ENLARGED, y: at.y / ENLARGED };
}
";
/// What scripts read from Wallpaper Engine in pixels of the scene, and what they read instead.
const PIXELS: [(&str, &str); 2] = [("engine.canvasSize", "SCENE"), ("input.cursorWorldPosition", "mouseInScene()")];

pub(crate) fn is_screen(layer: &Value) -> bool {
    layer["id"] == GROUP && layer["name"] == NAME
}

fn larger_script(text: &str, factor: f64) -> Option<String> {
    if !PIXELS.iter().any(|(old, _)| text.contains(old)) {
        return None;
    }
    let (strict, mut rest) = text.strip_prefix(STRICT).map_or(("", text.to_owned()), |rest| (STRICT, rest.to_owned()));
    for (old, new) in PIXELS {
        rest = rest.replace(old, new);
    }
    Some(format!("{strict}{}{rest}", HEAD.replace('@', &factor.to_string())))
}

fn normal_script(text: &str) -> Option<String> {
    let text = text.replace("\r\n", "\n");
    let (first, last) = HEAD.split_once('@')?;
    let (strict, rest) = text.split_once(first)?;
    let (_, rest) = rest.split_once(last)?;
    let mut rest = rest.to_owned();
    for (old, new) in PIXELS {
        rest = rest.replace(new, old);
    }
    Some(format!("{strict}{rest}"))
}

fn change_scripts(part: &mut Value, change: &dyn Fn(&str) -> Option<String>) {
    match part {
        Value::Array(all) => all.iter_mut().for_each(|v| change_scripts(v, change)),
        Value::Object(all) => {
            for (key, value) in all {
                match value.as_str().filter(|_| key == "script").map(change) {
                    Some(new) => *value = new.map_or_else(|| value.take(), Value::from),
                    None => change_scripts(value, change),
                }
            }
        }
        _ => {}
    }
}

/// The size a scene has in Wallpaper Engine.
pub(crate) fn size_of(scene: &Value) -> Option<Size> {
    let screen = &scene["general"]["orthogonalprojection"];
    let side = |name: &str| Some(screen[name].as_f64()?.round() as u32);
    Some([side("width")?, side("height")?])
}

impl Wallpaper {
    fn factor(&self) -> Option<f64> {
        let enlarged = self.objects().iter().any(is_screen);
        size_of(&self.scene).filter(|_| enlarged).map(|[_, h]| f64::from(h) / f64::from(NORMAL[1]))
    }

    /// Everything as in a scene of 1920x1080, see above.
    pub(crate) fn count_normally(&mut self) {
        if self.factor().is_none() {
            return;
        }
        for layer in self.objects_mut() {
            if layer["parent"] == GROUP && let Some(layer) = layer.as_object_mut() {
                layer.shift_remove("parent");
            }
            change_scripts(layer, &normal_script);
        }
    }

    /// The other way round.
    pub(crate) fn enlarge(&mut self) {
        let Some(factor) = self.factor() else { return };
        for layer in self.objects_mut() {
            if is_screen(layer) {
                continue;
            }
            change_scripts(layer, &|text| larger_script(text, factor));
            if layer["parent"].is_null() {
                layer["parent"] = GROUP.into();
            }
        }
    }

    /// Only for a wallpaper that counts normally.
    pub(crate) fn set_size(&mut self, size: Size) -> Result<()> {
        let now = size_of(&self.scene);
        if now == Some(size) {
            return Ok(());
        }
        if !SIZES.iter().any(|(s, _)| *s == size) || (now != Some(NORMAL) && self.factor().is_none()) {
            return Err(Problem::new("size", now.map_or_else(String::new, |[w, h]| format!("{w}x{h}"))));
        }
        self.objects_mut().retain(|layer| !is_screen(layer));
        let [width, height] = size;
        self.scene["general"]["orthogonalprojection"]["width"] = width.into();
        self.scene["general"]["orthogonalprojection"]["height"] = height.into();
        if size != NORMAL {
            let scale = f64::from(height) / f64::from(NORMAL[1]);
            self.objects_mut().insert(0, json!({
                "angles": "0 0 0", "disablepropagation": false, "id": GROUP, "name": NAME, "origin": "0 0 0",
                "parallaxDepth": "1 1", "scale": format!("{scale:.8} {scale:.8} {scale:.8}"), "solid": true, "visible": true,
            }));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::display::Changes;
    use crate::library;
    use crate::project::{Project, read};
    use crate::templates::Start;

    fn scene(p: &Project) -> Value {
        read(&p.wallpaper().join("scene.json")).unwrap()
    }

    #[test]
    fn a_larger_scene_is_the_normal_one_in_a_group() {
        let all = tempfile::tempdir().unwrap();
        let make = |title: &str, size: Size| {
            library::project(all.path(), &library::create(all.path(), title, Start::CharacterStage, Some(size)).unwrap()).unwrap()
        };
        let normal = make("Normal", NORMAL);
        assert!(!scene(&normal).to_string().contains("ENLARGED"));
        for (size, end) in &SIZES[1..] {
            let p = make(end, *size);
            assert_eq!(p.size(), Some(*size));
            let written = scene(&p);
            let layers = written["objects"].as_array().unwrap();
            assert!(is_screen(&layers[0]));
            assert!(layers[1..].iter().all(|l| l["parent"].is_u64()), "nothing is left at its old size");
            // Only the head of the scripts still asks Wallpaper Engine
            let text = written.to_string();
            assert!(!text.contains("engine.canvasSize"));
            assert_eq!(text.matches("input.cursorWorldPosition").count(), text.matches("function mouseInScene").count());

            // The program sees the normal one, also after saving several times
            for _ in 0..2 {
                p.save_display(&Changes::default()).unwrap();
                normal.save_display(&Changes::default()).unwrap();
                let (mut a, b) = (p.load().unwrap(), normal.load().unwrap());
                a.set_size(NORMAL).unwrap();
                assert_eq!(a.scene, b.scene);
            }
            assert_eq!(scene(&p)["objects"].as_array().unwrap().len(), layers.len());
        }
    }

    #[test]
    fn a_wallpaper_can_change_its_size_and_back() {
        let all = tempfile::tempdir().unwrap();
        library::create(all.path(), "Mine", Start::CharacterStage, None).unwrap();
        let p = library::project(all.path(), "mine").unwrap();
        let settings = p.wallpaper().join("project.json");
        let mut published = read(&settings).unwrap();
        published["workshopid"] = "1".into();
        fs::write(&settings, published.to_string()).unwrap();
        p.change_size(NORMAL).unwrap();
        let normal = (scene(&p), read(&settings).unwrap());
        for size in [[3840, 2160], [2560, 1440], NORMAL] {
            p.change_size(size).unwrap();
            assert_eq!((p.size(), p.display().unwrap().settings.len()), (Some(size), 38));
            assert_eq!(read(&settings).unwrap(), normal.1, "settings and page stay");
        }
        assert_eq!(scene(&p), normal.0);
        assert_eq!(p.change_size([1000, 1000]).unwrap_err().code, "size");
    }

    #[test]
    fn a_copy_in_another_size_has_the_characters_and_its_own_page() {
        let all = tempfile::tempdir().unwrap();
        library::create(all.path(), "Mine", Start::CharacterStage, None).unwrap();
        let p = library::project(all.path(), "mine").unwrap();
        for file in ["characters/alice/a.png", "characters/_removed/b.png", "wallpaper/scene.pkg", "wallpaper/materials/c.png"] {
            let path = p.root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }
        let settings = p.wallpaper().join("project.json");
        let mut published = read(&settings).unwrap();
        published["workshopid"] = "1".into();
        published["description"] = "About Alice".into();
        fs::write(&settings, published.to_string()).unwrap();

        assert_eq!(library::copy_in_size(all.path(), "mine", [3840, 2160]).unwrap(), "mine-4k");
        assert_eq!(library::copy_in_size(all.path(), "mine", [3840, 2160]).unwrap_err().code, "wallpaperExists");
        let large = library::project(all.path(), "mine-4k").unwrap();
        assert_eq!((large.size(), large.title()), (Some([3840, 2160]), "Mine".to_owned()));
        for (file, there) in [("characters/alice/a.png", true), ("characters/_removed", false), ("wallpaper/scene.pkg", false), ("wallpaper/materials/c.png", true)] {
            assert_eq!(large.root.join(file).exists(), there, "{file}");
        }
        let copied = read(&large.wallpaper().join("project.json")).unwrap();
        assert!(copied.get("workshopid").is_none());
        assert_eq!(copied["description"], "About Alice");

        // And back again
        assert_eq!(library::copy_in_size(all.path(), "mine-4k", [2560, 1440]).unwrap(), "mine-2k");
        assert_eq!(library::copy_in_size(all.path(), "mine-4k", NORMAL).unwrap(), "mine-1k");
        assert_eq!(scene(&library::project(all.path(), "mine-1k").unwrap()), scene(&p));
    }

    #[test]
    fn a_scene_of_another_size_is_left_alone() {
        let all = tempfile::tempdir().unwrap();
        library::create(all.path(), "Mine", Start::CharacterStage, None).unwrap();
        let p = library::project(all.path(), "mine").unwrap();
        let mut own = scene(&p);
        own["general"]["orthogonalprojection"] = json!({ "width": 2560, "height": 1440 });
        fs::write(p.wallpaper().join("scene.json"), own.to_string()).unwrap();
        p.save_display(&Changes::default()).unwrap();
        assert!(!scene(&p).to_string().contains("ENLARGED"));
        assert_eq!(library::copy_in_size(all.path(), "mine", [3840, 2160]).unwrap_err().code, "size");
        assert!(!all.path().join("mine-4k").exists(), "nothing is left behind");
        let changed = "\r\n".to_owned() + &larger_script("const a = engine.canvasSize;\n", 2.0).unwrap().replace('\n', "\r\n");
        assert_eq!(normal_script(&changed).unwrap(), "\nconst a = engine.canvasSize;\n");
    }
}
