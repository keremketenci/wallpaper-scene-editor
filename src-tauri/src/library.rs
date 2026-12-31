//! The folder with the wallpapers, each in its own subfolder: finds them, makes new ones and links
//! them into Wallpaper Engine.

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::problem::{At, Problem, Result};
use crate::project::{Project, slug, subfolders};
use crate::sizes::{SIZES, Size};
use crate::templates::Start;

const NO_WINDOW: u32 = 0x0800_0000;

/// The projects directly inside a folder, with their folder names.
pub fn projects(library: &Path) -> Vec<(String, Project)> {
    let folders = subfolders(library).unwrap_or_default();
    folders.into_iter().filter_map(|(name, folder)| Some((name, Project::open(&folder)?))).collect()
}

pub fn project(library: &Path, name: &str) -> Result<Project> {
    projects(library).into_iter().find(|(n, _)| n == name).map(|(_, p)| p).ok_or_else(|| Problem::new("gone", name))
}

/// The project a folder belongs to, with the folder that holds all of them.
pub fn around(folder: &Path) -> Option<(PathBuf, String)> {
    let project = folder.ancestors().find_map(Project::open)?.root;
    Some((project.parent()?.to_owned(), project.file_name()?.to_string_lossy().into_owned()))
}

/// The folder that was meant: itself, or the only place directly below it that has projects.
pub fn library(folder: &Path) -> PathBuf {
    if projects(folder).is_empty() {
        let below = subfolders(folder).unwrap_or_default();
        if let Some((_, found)) = below.into_iter().find(|(_, f)| !projects(f).is_empty()) {
            return found;
        }
    }
    folder.to_owned()
}

/// Makes a new project and returns its folder name.
pub fn create(library: &Path, title: &str, start: Start, size: Option<Size>) -> Result<String> {
    let name = slug(title);
    if name.is_empty() {
        return Err(Problem::new("wallpaperName", ""));
    }
    let root = library.join(&name);
    if root.exists() {
        return Err(Problem::new("wallpaperExists", name));
    }
    let made = Project::create(&root, title.trim(), start, size);
    if made.is_err() {
        let _ = fs::remove_dir_all(&root);
    }
    made.map(|()| name)
}

/// Copies a wallpaper with its characters, for another size of the scene. Only its folder is called differently.
/// Returns the name of the folder.
pub fn copy_in_size(library: &Path, name: &str, size: Size) -> Result<String> {
    let from = project(library, name)?;
    let base = SIZES.iter().find_map(|(_, end)| name.strip_suffix(end)?.strip_suffix('-')).unwrap_or(name);
    let end = SIZES.iter().find(|(s, _)| *s == size).map(|(_, end)| *end).ok_or_else(|| Problem::new("size", ""))?;
    let copy = format!("{base}-{end}");
    let root = library.join(&copy);
    if root.exists() {
        return Err(Problem::new("wallpaperExists", copy));
    }
    let made = from.copy_all(&root, size);
    if made.is_err() {
        let _ = fs::remove_dir_all(&root);
    }
    made.map(|()| copy)
}

/// Where Wallpaper Engine looks for own projects, `None` if it is not installed. The environment
/// variable WALLPAPER_ENGINE selects another installation.
pub fn engine() -> Option<PathBuf> {
    let installed = || {
        let key = windows_registry::CURRENT_USER.open("Software\\WallpaperEngine").ok()?;
        Some(Path::new(&key.get_string("installPath").ok()?).parent()?.to_owned())
    };
    let folder = std::env::var_os("WALLPAPER_ENGINE").map(PathBuf::from).or_else(installed)?;
    Some(folder.join("projects").join("myprojects")).filter(|f| f.is_dir())
}

/// The fonts that come with Wallpaper Engine.
pub fn fonts() -> Option<PathBuf> {
    Some(engine()?.ancestors().nth(2)?.join("assets").join("fonts"))
}

/// Wallpaper Engine only prepares the pictures of wallpapers in its own folder, directly or linked.
pub fn is_linked(engine: &Path, project: &Project) -> bool {
    let Ok(wallpaper) = project.wallpaper().canonicalize() else { return false };
    let inside = engine.canonicalize().is_ok_and(|e| wallpaper.starts_with(e));
    inside
        || subfolders(engine).unwrap_or_default().iter().any(|(_, f)| f.canonicalize().is_ok_and(|f| f == wallpaper))
}

/// Links the wallpaper into the folder of Wallpaper Engine. It stores the user's settings by the
/// name of the link, so a link whose target was moved away is replaced under the same name.
pub fn link(engine: &Path, name: &str, project: &Project) -> Result<()> {
    if is_linked(engine, project) {
        return Ok(());
    }
    let names = std::iter::once(name.to_owned()).chain((2..).map(|n| format!("{name}-{n}")));
    let free = |link: &PathBuf| match link.symlink_metadata() {
        Err(_) => true,
        // Removes only the link itself, never files
        Ok(m) => m.is_symlink() && !link.exists() && fs::remove_dir(link).is_ok(),
    };
    let link = names.map(|n| engine.join(n)).find(free).ok_or_else(|| Problem::new("linkFailed", name))?;
    let done = Command::new("cmd")
        .raw_arg(r#"/d /s /c "mklink /J "%LINK%" "%TARGET%"""#)
        .env("LINK", &link)
        .env("TARGET", project.wallpaper())
        .creation_flags(NO_WINDOW)
        .output()
        .at(&link)?;
    if done.status.success() && link.exists() {
        Ok(())
    } else {
        Err(Problem::new("linkFailed", String::from_utf8_lossy(&done.stderr).trim()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::read;

    #[test]
    fn character_stage_has_everything_but_a_character() {
        let all = tempfile::tempdir().unwrap();
        let name = create(all.path(), "Mine", Start::CharacterStage, None).unwrap();
        let p = project(all.path(), &name).unwrap();
        assert_eq!((p.title().as_str(), p.versions().unwrap().len(), p.background()), ("Mine", 0, [0, 0, 0]));
        assert!(p.has_smoke().unwrap());
        assert_eq!(p.display().unwrap().places.into_keys().collect::<Vec<_>>(), ["clock", "heart", "media"]);
        // Every file the scene names is there
        let scene = read(&p.wallpaper().join("scene.json")).unwrap();
        for layer in scene["objects"].as_array().unwrap() {
            let effects = layer["effects"].as_array().into_iter().flatten().map(|e| &e["file"]);
            for file in effects.chain([&layer["particle"]]).filter_map(|f| f.as_str()) {
                assert!(p.wallpaper().join(file).is_file(), "{file}");
            }
        }
    }

    #[test]
    fn a_new_wallpaper_is_found_copied_and_linked() {
        let top = tempfile::tempdir().unwrap();
        let (all, engine) = (top.path().join("all"), top.path().join("engine & 100%"));
        fs::create_dir_all(&all).unwrap();
        fs::create_dir_all(&engine).unwrap();

        assert_eq!(create(&all, " My First ", Start::Empty, None).unwrap(), "my-first");
        assert_eq!(create(&all, "My first", Start::Empty, None).unwrap_err().code, "wallpaperExists");
        assert_eq!(create(&all, "???", Start::Empty, None).unwrap_err().code, "wallpaperName");
        let first = project(&all, "my-first").unwrap();
        assert_eq!(first.title(), "My First");
        assert_eq!(first.versions().unwrap().len(), 0);
        assert_eq!(first.background(), [21, 33, 31]);
        assert_eq!(library(top.path()), all);
        assert_eq!(around(&first.wallpaper()), Some((all.clone(), "my-first".to_owned())));
        assert_eq!(around(&all), None);

        // Everything but the characters and the preview is copied
        let picture = "materials/characters/alice/sitting_original.png";
        for file in [picture, "materials/heart.png", "preview.jpg", "scene.pkg"] {
            let file = first.wallpaper().join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "x").unwrap();
        }
        fs::write(first.wallpaper().join("scene.json"), include_str!("sample_scene.json")).unwrap();
        let settings = first.wallpaper().join("project.json");
        let mut changed = read(&settings).unwrap();
        changed["preview"] = "preview.jpg".into();
        changed["description"] = "About Alice".into();
        fs::write(&settings, changed.to_string()).unwrap();
        assert_eq!(create(&all, "Second", Start::Copy(&first), None).unwrap(), "second");
        let second = project(&all, "second").unwrap();
        assert!(second.wallpaper().join("materials/heart.png").exists());
        for file in [picture, "preview.jpg", "scene.pkg"] {
            assert!(!second.wallpaper().join(file).exists(), "{file}");
        }
        assert!(read(&second.wallpaper().join("project.json")).unwrap().get("description").is_none());
        let ids = |p: &Project| -> Vec<u64> {
            let scene = read(&p.wallpaper().join("scene.json")).unwrap();
            scene["objects"].as_array().unwrap().iter().filter_map(|o| o["id"].as_u64()).collect()
        };
        assert_eq!((ids(&first), ids(&second)), (vec![7, 8], vec![8]));

        // A link that lost its target is replaced, anything else keeps its name
        assert!(!is_linked(&engine, &first));
        link(&engine, "my-first", &first).unwrap();
        assert!(is_linked(&engine, &first) && engine.join("my-first/scene.json").exists());
        link(&engine, "my-first", &second).unwrap();
        assert!(is_linked(&engine, &second) && engine.join("my-first-2/scene.json").exists());
        fs::rename(&first.root, all.join("moved")).unwrap();
        let moved = project(&all, "moved").unwrap();
        link(&engine, "my-first", &moved).unwrap();
        assert!(is_linked(&engine, &moved) && !engine.join("my-first-3").exists());
        for name in ["my-first", "my-first-2"] {
            fs::remove_dir(engine.join(name)).unwrap();
        }
        assert!(moved.wallpaper().join("scene.json").exists());
    }
}
