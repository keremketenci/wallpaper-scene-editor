//! Command line for scripts, so they change a wallpaper in the same way as the window does.
//! WALLPAPER_PROJECT is the folder of the wallpaper project.
//!
//! cargo run --example cli -- new <title>               a wallpaper next to this one: everything but its characters
//! cargo run --example cli -- stage <title>             the same with the template Character Stage
//! cargo run --example cli -- refresh <key>...          the pictures changed: update the wallpaper
//! cargo run --example cli -- cigarette <key> <x> <y> <length> <angle>
//!                                                      where its cigarette is, in pixels of its picture
//! cargo run --example cli -- motion <key> <motion.json> <hair.png>
//!                                                      how it moves, see motion.rs
//! cargo run --example cli -- compare <key> <key or picture> <folder>
//!                                                      what only one of two pictures has, see accessories.rs
//! cargo run --example cli -- accessory <key> <key or picture> <name> <parts> <own|other> <on|off>
//!                                                      makes parts that "compare" found switchable
//! cargo run --example cli -- cut <key> <key or picture> <own|other> <result.png> <painted.png>...
//!                                                      what the window shows as the result for something painted
//! cargo run --example cli -- find <folder>             where all characters would move, see find.rs
//! cargo run --example cli -- closed <folder>           the faces with closed eyes for these, see lids.rs
//! cargo run --example cli -- find-all                  makes all characters move that were never set up
//! cargo run --example cli -- display <changes.json>    clock, heart and so on, see display.rs
//! cargo run --example cli -- same-motion <key>         like another version of the same pose
//! cargo run --example cli -- add <batch.json> <folder> cut out, write previews to <folder>
//! cargo run --example cli -- add <batch.json> <folder> install

use std::path::{Path, PathBuf};
use std::{env, fs};

use wallpaper_scene_editor_lib::copying::What;
use wallpaper_scene_editor_lib::cutout::{self, Kind, Size};
use wallpaper_scene_editor_lib::items::{CIGARETTE, Item};
use wallpaper_scene_editor_lib::library;
use wallpaper_scene_editor_lib::models::Models;
use wallpaper_scene_editor_lib::motion::Motion;
use wallpaper_scene_editor_lib::project::{self, NewVersion, Place, Project};
use wallpaper_scene_editor_lib::templates::Start;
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
    place: Option<Place>,
}

type Any<T> = Result<T, Box<dyn std::error::Error>>;

fn add(p: &Project, e: &Entry, folder: &Path, install: bool) -> Any<()> {
    let source = p.inbox().join(&e.file);
    let im = cutout::open(&source)?;
    let (im, bg) = cutout::behind(im, None);
    let limit = e.limit.unwrap_or(bg.default_limit());
    let size = e.size.unwrap_or(cutout::guess_size(&im, &bg));
    let crop = e.crop.map_or_else(|| cutout::find_crop(&im, &bg, size, limit), Ok)?;
    let enlarged = folder.join(format!("{}.enlarged.png", e.file));
    let large = cutout::large_enough(&im, crop);
    if !large && !enlarged.exists() {
        cutout::enlarge(&im, &enlarged)?;
    }
    let big = if large { cutout::without_alpha(&im) } else { DynamicImage::from(cutout::open(&enlarged)?).into_rgb8() };
    let part = cutout::crop_enlarged(&big, im.width(), crop);
    let alpha = cutout::cut(&im, &bg, &part, limit, true)?;
    if !install {
        cutout::join(&part.plain, &alpha).save(folder.join(format!("{}.cutout.png", e.file)))?;
        println!("{} {:?} {size:?} {:?}", e.file, bg.kind, alpha.dimensions());
        return Ok(());
    }
    let source_size = [im.width(), im.height()];
    let same = p.same_spot(&e.character, &e.pose, source_size, crop, part.factor, [alpha.width(), alpha.height()])?;
    let label = e.label.clone().unwrap_or_else(|| project::auto_label(&e.character, &e.pose, &e.version));
    let tip = e.tip.map(|t| [0, 1].map(|i| ((t[i] - crop[i] as f64) * part.factor).round_ties_even() as i64));
    let v = p.add(&NewVersion {
        character: &e.character, pose: &e.pose, version: &e.version, label: &label,
        source: &source, source_size, enlarged: (!large).then_some(enlarged.as_path()), plain: &part.plain, alpha: &alpha,
        crop, tip, items: Vec::new(),
        limit: (bg.kind != Kind::Clear).then_some(limit),
        place: e.place.or(same).unwrap_or_else(|| cutout::auto_place(&alpha, size)),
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
        ["new", title] => {
            let all = p.root.parent().ok_or("the wallpaper has no folder above it")?;
            println!("created {}", library::create(all, title, Start::Copy(&p), None)?);
        }
        ["stage", title] => {
            let all = p.root.parent().ok_or("the wallpaper has no folder above it")?;
            println!("created {}", library::create(all, title, Start::CharacterStage, None)?);
        }
        ["refresh", keys @ ..] if !keys.is_empty() => {
            for key in keys {
                p.refresh(key)?;
                println!("refreshed {key}");
            }
        }
        ["cigarette", key, numbers @ ..] if numbers.len() == 4 => {
            let n = numbers.iter().map(|n| n.parse()).collect::<Result<Vec<f64>, _>>()?;
            let kind = CIGARETTE.to_owned();
            let item = Item { kind, x: n[0], y: n[1], length: n[2], angle: n[3], thickness: 1.0, on: true };
            p.edit(key, None, p.version(key)?.info.tip, vec![item], None)?;
            println!("placed the cigarette of {key}");
        }
        // Compares a version with a picture and writes what differs, without changing the wallpaper
        ["compare", key, second, folder] => {
            let compared = if p.version(second).is_ok() {
                p.compare_versions(key, second)?
            } else {
                p.compare_file(key, Path::new(second))?.0
            };
            fs::create_dir_all(folder)?;
            compared.other.save(Path::new(folder).join("other.png"))?;
            compared.parts.save(Path::new(folder).join("parts.png"))?;
            for (file, other) in [("things.png", false), ("other-things.png", true)] {
                let all = &compared.things[usize::from(other)];
                let width = compared.parts.width();
                let number = |x, y| all[(y * width + x) as usize].to_le_bytes();
                image::RgbImage::from_fn(width, compared.parts.height(), |x, y| image::Rgb([number(x, y)[0], number(x, y)[1], 0]))
                    .save(Path::new(folder).join(file))?;
            }
            let part = |n: u8| image::GrayImage::from_fn(compared.parts.width(), compared.parts.height(), |x, y| {
                image::Luma([if compared.parts.get_pixel(x, y).0[0] == n { 255 } else { 0 }])
            });
            for n in 1..=250 {
                let (mut size, mut sum) = (0, [0, 0]);
                for (x, y, v) in part(n).enumerate_pixels() {
                    if v.0[0] > 0 {
                        size += 1;
                        sum = [sum[0] + u64::from(x), sum[1] + u64::from(y)];
                    }
                }
                if size > 0 {
                    println!("{n}: {size} pixels around {:?}", sum.map(|s| s / size));
                }
            }
        }
        // What is painted is white, in the size of the picture; one result per painted picture: result.png, result-2.png...
        ["cut", key, second, drawn, result, painted @ ..] if !painted.is_empty() => {
            let compared = if p.version(second).is_ok() {
                p.compare_versions(key, second)?
            } else {
                p.compare_file(key, Path::new(second))?.0
            };
            for (n, painted) in painted.iter().enumerate() {
                let cut = compared.cut(&image::open(painted)?.into_luma8(), *drawn == "own").ok_or("nothing painted")?;
                let [with, without] = cut.shown(&compared.picture);
                let mut all = compared.picture.clone();
                let part = if *drawn == "own" { without } else { with };
                image::imageops::replace(&mut all, &part, cut.area[0].into(), cut.area[1].into());
                let result = Path::new(result);
                let stem = result.file_stem().unwrap_or_default().to_string_lossy();
                all.save(if n == 0 { result.to_owned() } else { result.with_file_name(format!("{stem}-{}.png", n + 1)) })?;
            }
        }
        // Adds what "compare" found: the numbers of its parts, "own" if the version itself was drawn with it
        ["worn", key, file] => p.version(key)?.worn()?.save(file)?,
        ["bare", key, file] => p.version(key)?.uncovered()?.save(file)?,
        ["accessory", key, second, name, parts, drawn, on] => {
            let compared = if p.version(second).is_ok() {
                p.compare_versions(key, second)?
            } else {
                p.compare_file(key, Path::new(second))?.0
            };
            // "2,4", or "1:370:118:570:305" for what is between these points
            let parts: Vec<Vec<u32>> =
                parts.split(',').map(|p| p.split(':').filter_map(|n| n.parse().ok()).collect()).collect();
            let chosen = image::GrayImage::from_fn(compared.parts.width(), compared.parts.height(), |x, y| {
                let n = u32::from(compared.parts.get_pixel(x, y).0[0]);
                let inside = |p: &Vec<u32>| match p[..] {
                    [part, left, top, right, bottom] => n == part && (left..right).contains(&x) && (top..bottom).contains(&y),
                    [part] => n == part,
                    _ => false,
                };
                image::Luma([if parts.iter().any(inside) { 255 } else { 0 }])
            });
            let cut = compared.cut(&compared.widened(&chosen, *drawn == "own"), *drawn == "own").ok_or("nothing chosen")?;
            println!("{name} is number {}", p.add_accessory(key, name, *on == "on", &cut)?);
        }
        ["motion", key, motion, hair] => {
            let motion = Motion::from_file(serde_json::from_str(&fs::read_to_string(motion)?)?)?;
            p.save_motion(key, motion, &image::open(hair)?.into_luma8())?;
            println!("{key} moves");
        }
        // Writes what the finder would do, without changing the wallpaper
        ["closed", folder] => {
            // The faces with closed eyes for what "find" wrote, in the form that the preview gets
            for entry in fs::read_dir(folder)? {
                let to = entry?.path();
                let motion = Motion::from_file(serde_json::from_slice(&fs::read(to.join("motion.json"))?)?)?;
                let hair = image::open(to.join("motion-hair.png"))?.into_luma8();
                let key = to.file_name().unwrap_or_default().to_string_lossy().replace('_', "/");
                let own = to.join("p.png");
                let picture = if own.exists() { own } else { p.version(&key)?.picture() };
                if let Some((face, lashes)) = motion.closed(&cutout::open(&picture)?, &hair) {
                    face.save(to.join("face.png"))?;
                    fs::write(to.join("lashes.json"), serde_json::to_string(&lashes)?)?;
                }
            }
        }
        ["find", folder] => {
            let models = Models::load()?;
            for v in p.versions()? {
                let start = std::time::Instant::now();
                let found = p.find_motion(&v, &models)?;
                let to = Path::new(folder).join(v.key.replace('/', "_"));
                fs::create_dir_all(&to)?;
                fs::write(to.join("motion.json"), serde_json::to_string_pretty(&found.motion)?)?;
                found.hair.save(to.join("motion-hair.png"))?;
                println!("{} {:?} unsure: {:?}", v.key, start.elapsed(), found.unsure);
            }
        }
        ["display", changes] => p.save_display(&serde_json::from_str(&fs::read_to_string(changes)?)?)?,
        ["find-all"] => {
            for done in p.find_all(&Models::load()?, |_| ())? {
                println!("{} unsure: {:?}", done.key, done.unsure);
            }
        }
        // Copies "body", "eyes", "hair", "cigarette" or the number of an accessory to other versions
        ["copy", key, what, to @ ..] => {
            let what = match *what {
                "body" => What::Body,
                "eyes" => What::Eyes,
                "hair" => What::Hair,
                "cigarette" => What::Cigarette,
                id => What::Accessory(id.parse()?),
            };
            let to: Vec<String> = to.iter().map(|k| (*k).to_owned()).collect();
            let start = std::time::Instant::now();
            let (done, missing) = p.copy(key, what, &to, |_| ())?;
            println!("{} copied in {:?}, not found: {missing:?}", done.len(), start.elapsed());
        }
        ["same-motion", key] => {
            let v = p.version(key)?;
            let (motion, hair) = p.pose_motion(&v)?.ok_or("no other version of this pose moves")?;
            p.save_motion(key, motion, &hair)?;
            println!("{key} moves");
        }
        ["add", batch, folder, rest @ ..] => {
            fs::create_dir_all(folder)?;
            let entries: Vec<Entry> = serde_json::from_str(&fs::read_to_string(batch)?)?;
            for e in &entries {
                add(&p, e, Path::new(folder), rest == ["install"])?;
            }
        }
        _ => return Err("usage: new <title> | refresh <key>... | cigarette <key> <x> <y> <length> <angle> | motion <key> <motion.json> <hair.png> | same-motion <key> | find <folder> | find-all | add <batch.json> <folder> [install]".into()),
    }
    Ok(())
}
