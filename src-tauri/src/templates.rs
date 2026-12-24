//! What a new wallpaper can start with.

use std::fs;
use std::path::Path;

use crate::problem::{At, Result};
use crate::project::Project;

/// What a new wallpaper starts with.
#[derive(Clone, Copy)]
pub enum Start<'a> {
    /// Only a background color
    Empty,
    /// Clock, media display, heart, audio bars and mouse trail, ready for a character
    CharacterStage,
    /// Everything of another wallpaper but its characters
    Copy(&'a Project),
}

pub const EMPTY: [&str; 2] = [include_str!("templates/empty/scene.json"), include_str!("templates/empty/project.json")];
pub const CHARACTER_STAGE: [&str; 2] =
    [include_str!("templates/character-stage/scene.json"), include_str!("templates/character-stage/project.json")];

macro_rules! character_stage {
    ($($file:literal,)*) => {
        &[$(($file, include_bytes!(concat!("templates/character-stage/", $file)))),*]
    };
}

/// All other files of the template
const FILES: &[(&str, &[u8])] = character_stage![
    "effects/audio_bars/effect.json",
    "effects/heart/effect.json",
    "effects/media_card/effect.json",
    "effects/mouse_trail/effect.json",
    "materials/cigarette_smoke.json",
    "materials/effects/audio_bars.json",
    "materials/effects/heart.json",
    "materials/effects/media_card.json",
    "materials/effects/mouse_trail.json",
    "materials/effects/mouse_trail_draw.json",
    "materials/effects/mouse_trail_keep.json",
    "particles/cigarette_smoke.json",
    "shaders/effects/audio_bars.frag",
    "shaders/effects/audio_bars.vert",
    "shaders/effects/heart.frag",
    "shaders/effects/heart.vert",
    "shaders/effects/media_card.frag",
    "shaders/effects/media_card.vert",
    "shaders/effects/mouse_trail.frag",
    "shaders/effects/mouse_trail.vert",
    "shaders/effects/mouse_trail_draw.frag",
    "shaders/effects/mouse_trail_draw.vert",
    "shaders/effects/mouse_trail_keep.frag",
    "shaders/effects/mouse_trail_keep.vert",
];

/// Writes everything but `scene.json` and `project.json`.
pub fn write_character_stage(wallpaper: &Path) -> Result<()> {
    for (file, content) in FILES {
        let path = wallpaper.join(file);
        let folder = path.parent().unwrap_or(wallpaper);
        fs::create_dir_all(folder).at(folder)?;
        fs::write(&path, content).at(&path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(folder: &Path, below: &str, found: &mut Vec<String>) {
        for entry in fs::read_dir(folder).unwrap().map(|e| e.unwrap()) {
            let name = format!("{below}{}", entry.file_name().to_string_lossy());
            if entry.path().is_dir() {
                files(&entry.path(), &format!("{name}/"), found);
            } else {
                found.push(name);
            }
        }
    }

    #[test]
    fn no_file_of_the_template_is_forgotten() {
        let mut found = Vec::new();
        files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src/templates/character-stage"), "", &mut found);
        found.retain(|f| f != "scene.json" && f != "project.json");
        found.sort();
        assert_eq!(found, FILES.iter().map(|(f, _)| (*f).to_owned()).collect::<Vec<_>>());
    }
}
