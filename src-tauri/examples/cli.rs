//! Command line for scripts, so they change a wallpaper in the same way as the window does.
//! WALLPAPER_PROJECT is the folder of the wallpaper project.
//!
//! cargo run --example cli -- refresh <key>...          the pictures changed: update the wallpaper
//! cargo run --example cli -- add <batch.json> <folder> cut out, write previews to <folder>
//! cargo run --example cli -- add <batch.json> <folder> install

use std::path::{Path, PathBuf};
use std::{env, fs};

use wallpaper_scene_editor_lib::cutout::{self, Kind, Size};
use wallpaper_scene_editor_lib::project::{self, NewVersion, Project};
use image::DynamicImage;
use serde::Deserialize;

/// One picture of the inbox. Everything after `tip` is guessed if missing.
#[derive(Deserialize)]
struct Entry {
    file: String,
    character: String,
    pose: String,
    version: String,
    /// Pixels of the inbox picture, null without a cigarette
    tip: Option<[f64; 2]>,
    size: Option<Size>,
    limit: Option<u8>,
    crop: Option<[i64; 4]>,
    label: Option<String>,
}

type Any<T> = Result<T, Box<dyn std::error::Error>>;

fn add(p: &Project, e: &Entry, folder: &Path, install: bool) -> Any<()> {
    let source = p.inbox().join(&e.file);
    let im = cutout::open(&source)?;
    let bg = cutout::background(&im);
    let limit = e.limit.unwrap_or(bg.default_limit());
    let size = e.size.unwrap_or(cutout::guess_size(&im, &bg));
    let enlarged = folder.join(format!("{}.enlarged.png", e.file));
    if !enlarged.exists() {
        cutout::enlarge(&im, &enlarged)?;
    }
    let crop = e.crop.map_or_else(|| cutout::find_crop(&im, &bg, size, limit), Ok)?;
    let part = cutout::crop_enlarged(&DynamicImage::from(cutout::open(&enlarged)?).into_rgb8(), crop);
    let alpha = cutout::cut(&im, &bg, &part, limit, true)?;
    if !install {
        cutout::join(&part.plain, &alpha).save(folder.join(format!("{}.cutout.png", e.file)))?;
        println!("{} {:?} {size:?} {:?}", e.file, bg.kind, alpha.dimensions());
        return Ok(());
    }
    let source_size = [im.width(), im.height()];
    let same = p.same_spot(&e.character, &e.pose, source_size, crop, part.factor, [alpha.width(), alpha.height()])?;
    let label = e.label.clone().unwrap_or_else(|| project::auto_label(&e.character, &e.pose, &e.version));
    let v = p.add(&NewVersion {
        character: &e.character, pose: &e.pose, version: &e.version, label: &label,
        source: &source, source_size, enlarged: &enlarged, plain: &part.plain, alpha: &alpha,
        crop, factor: part.factor, tip: e.tip,
        limit: (bg.kind != Kind::Clear).then_some(limit),
        place: same.unwrap_or_else(|| cutout::auto_place(&alpha, size)),
    })?;
    fs::remove_file(&source)?;
    println!("added {} as {}", v.key, v.info.id);
    Ok(())
}

fn main() -> Any<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let root = PathBuf::from(env::var_os("WALLPAPER_PROJECT").ok_or("WALLPAPER_PROJECT is not set")?);
    let p = Project::open(&root).ok_or("no wallpaper project found")?;
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["refresh", keys @ ..] if !keys.is_empty() => {
            for key in keys {
                p.refresh(key)?;
                println!("refreshed {key}");
            }
        }
        ["add", batch, folder, rest @ ..] => {
            fs::create_dir_all(folder)?;
            let entries: Vec<Entry> = serde_json::from_str(&fs::read_to_string(batch)?)?;
            for e in &entries {
                add(&p, e, Path::new(folder), rest == ["install"])?;
            }
        }
        _ => return Err("usage: refresh <key>... | add <batch.json> <folder> [install]".into()),
    }
    Ok(())
}
