//! What the window can ask for. Slow commands run outside the window's thread (`async`).

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{DynamicImage, GrayImage, ImageEncoder, RgbImage, RgbaImage};
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::http::{Request, Response, header};
use tauri::{Manager, Runtime, State, UriSchemeContext, UriSchemeResponder};

use crate::accessories::{Accessory, Compared, Cut as Taken, Made, Painted, Source};
use crate::copying::{Kept, What};
use crate::cutout::{self, Background, Cropped, Kind, Size, Stroke};
use crate::display::{Changes, Display};
use crate::enlarger;
use crate::find::{SetUp, Unsure};
use crate::items::{self, Item as Added};
use crate::library;
use crate::models::{self, Models};
use crate::lids;
use crate::motion::{Eye, Motion};
use crate::photos::Shot;
use crate::problem::{At, Problem, Result};
use crate::project::{self, NewVersion, Place, Project};
use crate::removed::Removed;
use crate::sizes::Size as SceneSize;
use crate::templates::Start;

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Enlarged {
    Sharp,
    /// Real-ESRGAN was not there.
    Missing,
    /// It does not work on this PC.
    Failed,
    /// Not wanted: the picture keeps its own details.
    Plain,
}

/// The picture that is being added. Nothing in the project changes until `add_version`.
struct Work {
    path: PathBuf,
    source: RgbaImage,
    background: Background,
    /// Holds the enlarged picture; deleted together with this struct.
    folder: tempfile::TempDir,
    enlarged: Option<RgbImage>,
    /// How it was enlarged.
    how: Enlarged,
    /// It was not: the picture is large enough.
    large: bool,
    part: Option<Cropped>,
    cutout: Option<GrayImage>,
    limit: Option<u8>,
}

/// The version whose picture is being edited. Its crop and size stay, so its place does too.
/// Nothing in the project changes until `save_edit`.
struct Edit {
    key: String,
    picture: RgbaImage,
    source: RgbaImage,
    background: Background,
    part: Cropped,
    /// Highest alpha "bring back" may reach, for pictures that came without a background.
    most: Option<GrayImage>,
    /// Set after the background was removed again: the new cutout and its strength.
    recut: Option<(GrayImage, u8)>,
}

/// Something that was cut out, and what it was made of.
struct Tried {
    cut: Taken,
    chosen: GrayImage,
}

/// Two pictures of a pose, to cut something out that only one of them has.
struct Comparison {
    key: String,
    compared: Compared,
    second: Source,
    /// What was chosen last.
    taken: Option<Tried>,
}

#[derive(Default)]
pub struct Session {
    library: Mutex<Option<PathBuf>>,
    project: Mutex<Option<Project>>,
    work: Mutex<Option<Work>>,
    edit: Mutex<Option<Edit>>,
    comparison: Mutex<Option<Comparison>>,
    /// What was painted of an accessory that is being changed.
    painted: Mutex<Option<GrayImage>>,
    /// The hair `find_motion` found last, and on which version.
    found: Mutex<Option<(String, GrayImage)>>,
    /// The versions that were changed by the last copy, as they were before.
    copied: Mutex<Vec<Kept>>,
}

/// A crash in one command must not block all later ones.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Session {
    fn project(&self) -> Result<Project> {
        lock(&self.project).clone().ok_or(Problem::new("noProject", ""))
    }
    fn library(&self) -> Result<PathBuf> {
        lock(&self.library).clone().ok_or(Problem::new("noProject", ""))
    }
    /// Switches to another wallpaper. Unfinished work of the last one is dropped.
    fn open(&self, project: Option<Project>) {
        *lock(&self.work) = None;
        *lock(&self.edit) = None;
        *lock(&self.comparison) = None;
        *lock(&self.found) = None;
        lock(&self.copied).clear();
        *lock(&self.project) = project;
    }
}

fn no_picture() -> Problem {
    Problem::new("noPicture", "")
}

/// The folder with the wallpapers. `project` is set if a certain one was meant.
#[derive(Serialize)]
pub struct Found {
    library: PathBuf,
    project: Option<String>,
}

/// Finds the folder with the wallpapers. Without `chosen` that is the wallpaper around the program,
/// else the folder used last time, else a folder above the program that has wallpapers.
#[tauri::command(async)]
pub fn open_library(folder: Option<PathBuf>, chosen: bool, session: State<Session>) -> Result<Option<Found>> {
    let exe = std::env::current_exe()?;
    let of = |(library, project)| Found { library, project: Some(project) };
    let all = |library| Found { library, project: None };
    let found = match folder.filter(|f| f.is_dir()) {
        Some(folder) if chosen => match library::around(&folder) {
            Some(meant) => Some(of(meant)),
            None if folder.join("project.json").exists() => return Err(Problem::new("notAProject", "")),
            None => Some(all(library::library(&folder))),
        },
        last => library::around(&exe).map(of).or_else(|| {
            let last = last.map(|f| library::around(&f).map_or_else(|| library::library(&f), |(library, _)| library));
            let above = || exe.ancestors().skip(1).find(|f| !library::projects(f).is_empty()).map(Path::to_owned);
            last.or_else(above).map(all)
        }),
    };
    if let Some(found) = &found {
        session.open(None);
        *lock(&session.library) = Some(found.library.clone());
    }
    Ok(found)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    /// Name of its folder.
    name: String,
    title: String,
    pictures: usize,
    background: [u8; 3],
    /// Width and height of the scene.
    size: Option<SceneSize>,
    /// Shows up in Wallpaper Engine. `None` if that is not installed.
    linked: Option<bool>,
}

#[tauri::command(async)]
pub fn wallpapers(session: State<Session>) -> Result<Vec<Listed>> {
    let engine = library::engine();
    let listed = library::projects(&session.library()?).into_iter().map(|(name, p)| Listed {
        title: p.title(),
        pictures: p.versions().map_or(0, |v| v.len()),
        background: p.background(),
        size: p.size(),
        linked: engine.as_ref().map(|e| library::is_linked(e, &p)),
        name,
    });
    Ok(listed.collect())
}

/// What the window asks for, see `Start`. `copy` has the name of the other wallpaper.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StartWith {
    Empty,
    CharacterStage,
    Copy(String),
}

/// Makes a wallpaper and returns its name.
#[tauri::command(async)]
pub fn create_wallpaper(title: String, start: StartWith, size: SceneSize, session: State<Session>) -> Result<String> {
    let all = session.library()?;
    match start {
        StartWith::Empty => library::create(&all, &title, Start::Empty, Some(size)),
        StartWith::CharacterStage => library::create(&all, &title, Start::CharacterStage, Some(size)),
        StartWith::Copy(name) => library::create(&all, &title, Start::Copy(&library::project(&all, &name)?), Some(size)),
    }
}

/// Changes the size of the scene of a wallpaper.
#[tauri::command(async)]
pub fn change_wallpaper_size(name: String, size: SceneSize, session: State<Session>) -> Result<()> {
    library::project(&session.library()?, &name)?.change_size(size)
}

/// Copies a wallpaper with its characters, for another size of the scene. Returns the name of the copy.
#[tauri::command(async)]
pub fn copy_wallpaper(name: String, size: SceneSize, session: State<Session>) -> Result<String> {
    library::copy_in_size(&session.library()?, &name, size)
}

/// Makes a wallpaper show up in Wallpaper Engine. Does nothing if that is not installed.
#[tauri::command(async)]
pub fn link_wallpaper(name: String, session: State<Session>) -> Result<()> {
    let p = library::project(&session.library()?, &name)?;
    library::engine().map_or(Ok(()), |engine| library::link(&engine, &name, &p))
}

#[tauri::command(async)]
pub fn open_wallpaper(name: String, session: State<Session>) -> Result<()> {
    let p = library::project(&session.library()?, &name)?;
    session.open(Some(p));
    Ok(())
}

#[tauri::command(async)]
pub fn close_wallpaper(session: State<Session>) {
    session.open(None);
}

/// Something the user can download with a button.
#[derive(Serialize)]
pub struct DownloadInfo {
    ready: bool,
    pages: Vec<&'static str>,
    folder: PathBuf,
    /// Bytes to download.
    size: usize,
}

#[tauri::command(async)]
pub fn enlarger_info() -> Result<DownloadInfo> {
    Ok(DownloadInfo {
        ready: enlarger::ready(),
        pages: vec![enlarger::PAGE],
        folder: enlarger::folder()?,
        size: enlarger::SIZE,
    })
}

#[tauri::command]
pub async fn install_enlarger(progress: Channel<f64>) -> Result<()> {
    enlarger::install(|part| {
        let _ = progress.send(part);
    })
    .await
}

/// What finds where a character moves.
#[tauri::command(async)]
pub fn finder_info() -> Result<DownloadInfo> {
    Ok(DownloadInfo {
        ready: models::ready(),
        pages: models::pages().to_vec(),
        folder: models::folder()?,
        size: models::size(),
    })
}

#[tauri::command]
pub async fn install_finder(progress: Channel<f64>) -> Result<()> {
    models::install(|part| {
        let _ = progress.send(part);
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    key: String,
    /// Stays the same when the version gets another name.
    id: u64,
    label: String,
    character: String,
    pose: String,
    version: String,
    /// It moves or was set up to move.
    motion: bool,
    /// The default character.
    start: bool,
    /// Shown when its character is picked.
    first: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    root: PathBuf,
    title: String,
    /// The scene has a smoke layer.
    smoke: bool,
    /// What is on the screen besides the characters.
    display: Display,
    background: [u8; 3],
    inbox: Vec<String>,
    versions: Vec<Item>,
}

#[tauri::command(async)]
pub fn overview(session: State<Session>) -> Result<Overview> {
    let p = session.project()?;
    let versions = p.versions()?;
    let w = p.load()?;
    let start = w.chosen(&versions).map(|v| v.info.id);
    let defaults = w.defaults(&versions);
    let versions = versions.into_iter().map(|v| Item {
        id: v.info.id,
        start: start == Some(v.info.id),
        first: defaults.contains(&v.info.id.to_string()),
        motion: v.was_set_up(),
        key: v.key,
        label: v.info.label,
        character: v.info.character,
        pose: v.info.pose,
        version: v.info.version,
    });
    Ok(Overview {
        title: p.title(),
        smoke: p.has_smoke()?,
        display: p.display()?,
        background: p.background(),
        inbox: p.waiting()?,
        versions: versions.collect(),
        root: p.root,
    })
}

/// Copies a picture from somewhere else into the inbox. Returns its name there.
#[tauri::command(async)]
pub fn import_picture(path: PathBuf, session: State<Session>) -> Result<String> {
    let inbox = session.project()?.inbox();
    let name = path.file_name().ok_or_else(no_picture)?;
    let text = name.to_string_lossy().into_owned();
    if !project::is_picture(&path) {
        return Err(Problem::new("notAPicture", text));
    }
    if inbox.join(name) == path {
        return Ok(text);
    }
    fs::create_dir_all(&inbox).at(&inbox)?;
    let data = fs::read(&path).at(&path)?;
    let to = free_name(&inbox, &text, &data);
    if !to.exists() {
        fs::write(&to, data).at(&to)?;
    }
    Ok(to.file_name().unwrap_or_default().to_string_lossy().into_owned())
}

/// Pictures from the AI often have the same name: another one becomes "name (2).png". A picture that
/// is there already keeps its name.
fn free_name(folder: &Path, name: &str, data: &[u8]) -> PathBuf {
    let (start, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let names = std::iter::once(name.to_owned()).chain((2..).map(|n| format!("{start} ({n}).{ext}")));
    let free = |path: &PathBuf| !path.exists() || fs::read(path).is_ok_and(|old| old == data);
    names.map(|name| folder.join(name)).find(free).expect("the names never end")
}

#[derive(Serialize)]
pub struct Picture {
    width: u32,
    height: u32,
    background: Kind,
    limit: u8,
    size: Size,
    /// Clearly smaller than the finished picture, so Real-ESRGAN makes it sharper. Up to 1.5 times it
    /// still has more pixels than a 1080p or 1440p screen shows.
    small: bool,
}

/// Opens a picture of the inbox.
#[tauri::command(async)]
pub fn open_picture(name: String, session: State<Session>) -> Result<Picture> {
    let mut work = lock(&session.work);
    *work = None;
    let p = session.project()?;
    if !p.waiting()?.contains(&name) {
        return Err(Problem::new("gone", name));
    }
    let path = p.inbox().join(&name);
    let (new, picture) = opened(path, None)?;
    *work = Some(new);
    Ok(picture)
}

/// Whether the picture of the inbox is transparent already, if the program got that wrong. What was cut out has to
/// be cut out again.
#[tauri::command(async)]
pub fn set_transparent(clear: bool, session: State<Session>) -> Result<Picture> {
    let mut work = lock(&session.work);
    let path = work.as_ref().ok_or_else(no_picture)?.path.clone();
    let (new, picture) = opened(path, Some(clear))?;
    *work = Some(new);
    Ok(picture)
}

fn opened(path: PathBuf, clear: Option<bool>) -> Result<(Work, Picture)> {
    let (source, background) = cutout::behind(cutout::open(&path)?, clear);
    let size = cutout::guess_size(&source, &background);
    let crop = cutout::find_crop(&source, &background, size, background.default_limit());
    let picture = Picture {
        width: source.width(),
        height: source.height(),
        background: background.kind,
        limit: background.default_limit(),
        size,
        small: crop.map_or(true, |crop| cutout::factor(crop) > 1.5),
    };
    let work = Work {
        path,
        source,
        background,
        folder: tempfile::tempdir()?,
        enlarged: None,
        how: Enlarged::Missing,
        large: false,
        part: None,
        cutout: None,
        limit: None,
    };
    Ok((work, picture))
}

/// What the buttons for the place of a picture need to know about it.
#[derive(Serialize)]
pub struct Shape {
    /// Column of the centre of visual mass.
    center: f64,
    /// What can be seen: left, top, right and bottom.
    seen: [i64; 4],
}

impl Shape {
    fn of(alpha: &GrayImage) -> Self {
        Self { center: cutout::mass_center(alpha), seen: cutout::seen(alpha) }
    }
}

#[derive(Serialize)]
pub struct Cut {
    width: u32,
    height: u32,
    crop: [i64; 4],
    factor: f64,
    #[serde(flatten)]
    shape: Shape,
    how: Enlarged,
}

/// Removes the background, if it is not transparent already. The first time also enlarges the
/// picture, which takes a while with Real-ESRGAN. Only transparent pictures can do without that
/// (`sharpen`), the others are cut out more exactly in the large picture.
#[tauri::command(async)]
pub fn cut(size: Size, limit: u8, shadow: bool, sharpen: bool, session: State<Session>) -> Result<Cut> {
    let mut work = lock(&session.work);
    let w = work.as_mut().ok_or_else(no_picture)?;
    let crop = cutout::find_crop(&w.source, &w.background, size, limit)?;
    let large = cutout::large_enough(&w.source, crop);
    let sharpen = !large && (sharpen || w.background.kind != Kind::Clear);
    // Chosen differently, or Real-ESRGAN was downloaded meanwhile
    if large != w.large || sharpen == (w.how == Enlarged::Plain) || w.how == Enlarged::Missing && enlarger::ready() {
        w.enlarged = None;
    }
    if w.enlarged.is_none() && large {
        (w.how, w.part) = (Enlarged::Plain, None);
        w.enlarged = Some(cutout::without_alpha(&w.source));
    } else if w.enlarged.is_none() {
        let path = w.folder.path().join("enlarged.png");
        w.how = if !sharpen {
            Enlarged::Plain
        } else if cutout::enlarge(&w.source, &path).is_ok() {
            Enlarged::Sharp
        } else if enlarger::ready() {
            Enlarged::Failed
        } else {
            Enlarged::Missing
        };
        if w.how != Enlarged::Sharp {
            cutout::enlarge_softly(&w.source, &path)?;
        }
        w.part = None;
        w.enlarged = Some(DynamicImage::from(cutout::open(&path)?).into_rgb8());
    }
    w.large = large;
    let enlarged = w.enlarged.as_ref().ok_or_else(no_picture)?;
    if w.part.as_ref().is_none_or(|p| p.crop != crop) {
        w.part = Some(cutout::crop_enlarged(enlarged, w.source.width(), crop));
    }
    let part = w.part.as_ref().ok_or_else(no_picture)?;
    let alpha = cutout::cut(&w.source, &w.background, part, limit, shadow)?;
    let done = Cut {
        width: alpha.width(),
        height: alpha.height(),
        crop,
        factor: part.factor,
        shape: Shape::of(&alpha),
        how: w.how,
    };
    w.cutout = Some(alpha);
    w.limit = (w.background.kind != Kind::Clear).then_some(limit);
    Ok(done)
}

/// The same place as an existing version of this pose if the pictures match, else by size.
#[tauri::command(async)]
pub fn suggest_place(character: String, pose: String, size: Size, session: State<Session>) -> Result<Place> {
    let work = lock(&session.work);
    let w = work.as_ref().ok_or_else(no_picture)?;
    let (Some(part), Some(alpha)) = (&w.part, &w.cutout) else { return Err(no_picture()) };
    let source = [w.source.width(), w.source.height()];
    let same = session.project()?.same_spot(
        &character, &pose, source, part.crop, part.factor, [alpha.width(), alpha.height()],
    )?;
    Ok(same.unwrap_or_else(|| cutout::auto_place(alpha, size)))
}

#[derive(Deserialize)]
pub struct Names {
    character: String,
    pose: String,
    version: String,
}

fn pixel(at: [f64; 2]) -> [i64; 2] {
    at.map(|n| n.round() as i64)
}

/// Puts the cutout into the wallpaper. The tip and the items are in its pixels. Returns the key of the new version.
#[tauri::command(async)]
pub fn add_version(
    names: Names, tip: Option<[f64; 2]>, items: Vec<Added>, smoke: f64, strokes: Vec<Stroke>, place: Place,
    session: State<Session>,
) -> Result<String> {
    let mut work = lock(&session.work);
    let p = session.project()?;
    let w = work.as_ref().ok_or_else(no_picture)?;
    let (Some(part), Some(cutout)) = (&w.part, &w.cutout) else { return Err(no_picture()) };
    let mut alpha = cutout.clone();
    let most = (w.background.kind == Kind::Clear).then_some(cutout);
    cutout::retouch(&mut alpha, &strokes, part.crop, part.factor, most);
    let v = p.add(&NewVersion {
        character: &names.character,
        pose: &names.pose,
        version: &names.version,
        label: &project::auto_label(&names.character, &names.pose, &names.version),
        source: &w.path,
        source_size: [w.source.width(), w.source.height()],
        enlarged: (!w.large).then(|| w.folder.path().join("enlarged.png")).as_deref(),
        plain: &part.plain,
        alpha: &alpha,
        crop: part.crop,
        tip: tip.map(pixel),
        items,
        limit: w.limit,
        place,
    })?;
    p.set_smoke_opacity(&v.key, smoke)?;
    let source = w.path.clone();
    *work = None;
    // Its copy is in the version's folder now. If it cannot be deleted, it only stays in the inbox
    let _ = fs::remove_file(&source);
    Ok(v.key)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    width: u32,
    height: u32,
    #[serde(flatten)]
    shape: Shape,
    place: Place,
    /// The picture was drawn with a cigarette, which was cut out of it.
    cut_out: bool,
    /// Where smoke starts if the cigarette is part of the picture. In pixels of the finished picture.
    tip: Option<[i64; 2]>,
    items: Vec<Added>,
    /// How strong the smoke is at first, up to 1.
    smoke: f64,
    accessories: Vec<Accessory>,
}

#[tauri::command(async)]
pub fn version_details(key: String, session: State<Session>) -> Result<Details> {
    let p = session.project()?;
    let v = p.version(&key)?;
    let [width, height] = v.info.size;
    Ok(Details {
        width,
        height,
        shape: Shape::of(&cutout::alpha_of(&v.picture())?),
        place: p.place_of(&v)?,
        cut_out: v.cigarette()?.is_some(),
        tip: v.info.tip,
        items: p.items_of(&v)?,
        smoke: p.smoke_opacity(&v)?,
        accessories: v.info.accessories,
    })
}

/// Another name, name in Wallpaper Engine or position. Returns the key, which follows the name.
#[tauri::command(async)]
pub fn change_version(
    key: String, version: Option<String>, label: Option<String>, place: Option<Place>, session: State<Session>,
) -> Result<String> {
    let p = session.project()?;
    let Some(version) = version else {
        p.change(&key, label.as_deref(), place)?;
        return Ok(key);
    };
    if place.is_some() {
        p.change(&key, None, place)?;
    }
    *lock(&session.edit) = None;
    p.rename(&key, &version, label.as_deref())
}

#[derive(Serialize)]
pub struct Editing {
    #[serde(flatten)]
    cut: Cut,
    background: Kind,
    limit: u8,
}

/// Opens the picture of a version for editing. Slow only if its enlarged picture is missing, which
/// is not in Git.
#[tauri::command(async)]
pub fn edit_version(key: String, session: State<Session>) -> Result<Editing> {
    let mut edit = lock(&session.edit);
    *edit = None;
    let v = session.project()?.version(&key)?;
    let missing = || Problem::new("noOriginal", &v.info.label);
    let crop = v.info.crop.ok_or_else(missing)?;
    let clear = v.info.transparent.or(v.info.background_limit.map(|_| false));
    let (source, background) = cutout::behind(cutout::open(&v.original()?.ok_or_else(missing)?)?, clear);
    let picture = cutout::open(&v.picture())?;
    let [width, height] = v.info.size;
    let rgb = |path: &Path| Ok::<_, Problem>(DynamicImage::from(cutout::open(path)?).into_rgb8());
    let (cropped, enlarged) = (v.step("4_cropped.png"), v.step("3_enlarged-4x.png"));
    let plain = if cropped.exists() {
        rgb(&cropped)?
    } else {
        let large = !enlarged.exists() && cutout::large_enough(&source, crop);
        if !enlarged.exists() && !large {
            let folder = tempfile::tempdir()?;
            let path = folder.path().join("enlarged.png");
            cutout::enlarge(&source, &path)?;
            fs::copy(&path, &enlarged).at(&enlarged)?;
        }
        // The first pictures were cut to slightly different sizes than new ones
        let big = if large { cutout::without_alpha(&source) } else { rgb(&enlarged)? };
        let plain = cutout::part_of(&big, source.width(), crop, (width, height));
        plain.save(&cropped)?;
        plain
    };
    if plain.dimensions() != (width, height) || picture.dimensions() != (width, height) {
        return Err(missing());
    }
    let part = Cropped { plain, crop, factor: width as f64 / (crop[2] - crop[0]) as f64 };
    let most = match background.kind {
        Kind::Clear => Some(cutout::cut(&source, &background, &part, 0, false)?),
        _ => None,
    };
    let editing = Editing {
        cut: Cut { width, height, crop, factor: part.factor, shape: Shape::of(&cutout::alpha(&picture)), how: Enlarged::Sharp },
        background: background.kind,
        limit: v.info.background_limit.unwrap_or(background.default_limit()),
    };
    *edit = Some(Edit { key, picture, source, background, part, most, recut: None });
    Ok(editing)
}

/// Removes the background of the edited picture again. Returns its new shape.
#[tauri::command(async)]
pub fn recut(limit: u8, shadow: bool, session: State<Session>) -> Result<Shape> {
    let mut edit = lock(&session.edit);
    let e = edit.as_mut().ok_or_else(no_picture)?;
    let alpha = cutout::cut(&e.source, &e.background, &e.part, limit, shadow)?;
    let shape = Shape::of(&alpha);
    e.recut = Some((alpha, limit));
    Ok(shape)
}

/// Stores the edited picture, the start of its smoke and its items (pixels of the finished picture).
#[tauri::command(async)]
pub fn save_edit(
    key: String, strokes: Vec<Stroke>, tip: Option<[f64; 2]>, items: Vec<Added>, smoke: f64, session: State<Session>,
) -> Result<()> {
    let mut edit = lock(&session.edit);
    let e = edit.as_ref().filter(|e| e.key == key).ok_or_else(no_picture)?;
    let new = (e.recut.is_some() || !strokes.is_empty()).then(|| {
        let start = match &e.recut {
            Some((alpha, _)) => cutout::join(&e.part.plain, alpha),
            None => e.picture.clone(),
        };
        let mut alpha = cutout::alpha(&start);
        cutout::retouch(&mut alpha, &strokes, e.part.crop, e.part.factor, e.most.as_ref());
        cutout::with_alpha(start, &alpha, &e.part.plain)
    });
    let limit = e.recut.as_ref().map(|(_, limit)| *limit);
    let p = session.project()?;
    p.edit(&key, new.as_ref(), tip.map(pixel), items, limit)?;
    p.set_smoke_opacity(&key, smoke)?;
    *edit = None;
    Ok(())
}

/// The start of the smoke and the items of a version, without a new picture.
#[tauri::command(async)]
pub fn save_items(
    key: String, tip: Option<[f64; 2]>, items: Vec<Added>, smoke: f64, session: State<Session>,
) -> Result<()> {
    let p = session.project()?;
    p.set_items(&key, tip.map(pixel), items)?;
    p.set_smoke_opacity(&key, smoke)
}

/// The second picture: a version of the same pose, or a file.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Second {
    Version(String),
    File(PathBuf),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Differences {
    width: u32,
    height: u32,
    /// The second picture is as sharp as it can be.
    sharp: bool,
}

/// Looks for what only one of two pictures has. They become the pictures `compare/...`, see `picture`.
#[tauri::command(async)]
pub fn compare_pictures(key: String, second: Second, session: State<Session>) -> Result<Differences> {
    let mut comparison = lock(&session.comparison);
    *comparison = None;
    let p = session.project()?;
    let (compared, sharp, second) = match second {
        Second::Version(other) => (p.compare_versions(&key, &other)?, true, Source::Version(p.version(&other)?.info.id)),
        Second::File(path) => {
            let (compared, sharp) = p.compare_file(&key, &path)?;
            (compared, sharp, Source::File)
        }
    };
    let (width, height) = compared.picture.dimensions();
    *comparison = Some(Comparison { key, compared, second, taken: None });
    Ok(Differences { width, height, sharp })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reopened {
    width: u32,
    height: u32,
    /// The version itself has it, not the second picture.
    drawn: bool,
    /// The second picture is not known anymore, so it only shows what was cut out.
    missing: bool,
}

/// To change what belongs to an accessory. Like `compare_pictures`; what was painted is the picture `painted-before`.
#[tauri::command(async)]
pub fn reopen_accessory(key: String, id: u32, session: State<Session>) -> Result<Reopened> {
    let mut comparison = lock(&session.comparison);
    *comparison = None;
    let old = session.project()?.reopen_accessory(&key, id)?;
    let (width, height) = old.chosen.dimensions();
    *lock(&session.painted) = Some(old.chosen);
    *comparison = Some(Comparison { key, compared: old.compared, second: old.second, taken: None });
    Ok(Reopened { width, height, drawn: old.drawn, missing: old.missing })
}

#[derive(Deserialize)]
struct Chosen {
    /// Left, top, width and height of the part of the picture that the pixels are for.
    area: [u32; 4],
    /// The version itself has it, not the second picture.
    drawn: bool,
}

/// Cuts out what was chosen. Gets one byte per pixel, 255 where it is. Returns the area that looks different
/// then and its raw pixels: without it if the picture was drawn with it, or else with it.
#[tauri::command(async)]
pub fn try_accessory(request: tauri::ipc::Request, session: State<Session>) -> Result<tauri::ipc::Response> {
    let wrong = || Problem::from(std::io::Error::from(std::io::ErrorKind::InvalidData));
    let tauri::ipc::InvokeBody::Raw(pixels) = request.body() else { return Err(wrong()) };
    let chosen = request.headers().get("chosen").and_then(|c| serde_json::from_slice::<Chosen>(c.as_bytes()).ok());
    let Chosen { area: [left, top, w, h], drawn } = chosen.ok_or_else(wrong)?;
    let part = GrayImage::from_raw(w, h, pixels.clone()).ok_or_else(wrong)?;
    let mut comparison = lock(&session.comparison);
    let c = comparison.as_mut().ok_or_else(no_picture)?;
    let mut chosen = GrayImage::new(c.compared.picture.width(), c.compared.picture.height());
    image::imageops::replace(&mut chosen, &part, left.into(), top.into());
    c.taken = c.compared.cut(&chosen, drawn).map(|cut| Tried { cut, chosen });
    let taken = &c.taken.as_ref().ok_or_else(|| Problem::new("nothingChosen", ""))?.cut;
    let [with, without] = taken.shown(&c.compared.picture);
    let mut bytes: Vec<u8> = taken.area.iter().flat_map(|n| n.to_le_bytes()).collect();
    bytes.extend_from_slice(if drawn { &without } else { &with });
    Ok(tauri::ipc::Response::new(bytes))
}

/// Adds what was tried last to the version. `on`: it is worn at first. `id`: it takes the place of this one.
#[tauri::command(async)]
pub fn add_accessory(name: String, on: bool, id: Option<u32>, session: State<Session>) -> Result<()> {
    let mut comparison = lock(&session.comparison);
    let c = comparison.as_ref().ok_or_else(no_picture)?;
    let taken = c.taken.as_ref().ok_or_else(|| Problem::new("nothingChosen", ""))?;
    let made = Made { second: c.second.clone(), exact: true };
    let painted = Painted { cut: &taken.cut, compared: &c.compared, chosen: &taken.chosen, made };
    let p = session.project()?;
    match id {
        Some(id) => p.change_accessory(&c.key, id, name.trim(), on, &painted)?,
        None => drop(p.add_painted(&c.key, name.trim(), on, &painted)?),
    }
    *comparison = None;
    Ok(())
}

#[tauri::command(async)]
pub fn close_comparison(session: State<Session>) {
    *lock(&session.comparison) = None;
    *lock(&session.painted) = None;
}

/// Shown when its character is picked in Wallpaper Engine. `start`: also the character that is there at first.
#[tauri::command(async)]
pub fn make_default(key: String, start: bool, session: State<Session>) -> Result<()> {
    session.project()?.make_default(&key, start)
}

/// All of a version, changed. Those that are missing are taken out.
#[tauri::command(async)]
pub fn save_accessories(key: String, accessories: Vec<Accessory>, session: State<Session>) -> Result<()> {
    session.project()?.set_accessories(&key, accessories)
}

/// Only what was changed.
#[tauri::command(async)]
pub fn save_display(changes: Changes, session: State<Session>) -> Result<()> {
    session.project()?.save_display(&changes)
}

#[derive(Serialize)]
pub struct SavedPhoto {
    name: String,
    /// The version it shows, `None` if it cannot be changed.
    key: Option<String>,
    /// Milliseconds since 1970.
    modified: u64,
}

#[tauri::command(async)]
pub fn photos(session: State<Session>) -> Result<Vec<SavedPhoto>> {
    let photos = session.project()?.photos()?.into_iter().map(|p| SavedPhoto {
        name: p.name,
        key: p.key,
        modified: p.modified.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |t| t.as_millis() as u64),
    });
    Ok(photos.collect())
}

#[derive(Serialize)]
pub struct OpenPhoto {
    #[serde(flatten)]
    shot: Shot,
    width: u32,
}

/// What a saved photo shows.
#[tauri::command(async)]
pub fn photo(name: String, session: State<Session>) -> Result<OpenPhoto> {
    let (shot, width) = session.project()?.photo(&name)?;
    Ok(OpenPhoto { shot, width })
}

/// Saves a still picture of the screen: one character on a plain color. `replace` is the name of the
/// photo that is changed. Returns its path.
#[tauri::command(async)]
pub fn save_photo(shot: Shot, width: u32, replace: Option<String>, session: State<Session>) -> Result<PathBuf> {
    session.project()?.save_photo(&shot, width, replace.as_deref())
}

/// How a version moves, `None` if that was never set up. The painted hair is the picture `hair/<key>`.
#[tauri::command(async)]
pub fn motion(key: String, session: State<Session>) -> Result<Option<Motion>> {
    session.project()?.version(&key)?.motion()
}

/// The same for a version that was never set up, from another one of its pose. The hair is the picture
/// `pose-hair/<key>`.
#[tauri::command(async)]
pub fn pose_motion(key: String, session: State<Session>) -> Result<Option<Motion>> {
    let p = session.project()?;
    Ok(p.pose_motion(&p.version(&key)?)?.map(|(motion, _)| motion))
}

#[derive(Serialize)]
pub struct FoundMotion {
    motion: Motion,
    unsure: Vec<Unsure>,
}

/// Finds where a version moves. The hair is the picture `found-hair/<key>`.
#[tauri::command(async)]
pub fn find_motion(key: String, session: State<Session>) -> Result<FoundMotion> {
    let p = session.project()?;
    let found = p.find_motion(&p.version(&key)?, &Models::load()?)?;
    *lock(&session.found) = Some((key, found.hair));
    Ok(FoundMotion { motion: found.motion, unsure: found.unsure })
}

#[derive(Deserialize)]
struct Eyes {
    area: [u32; 4],
    eyes: Vec<Eye>,
}

/// For the preview: what a face looks like with closed eyes, see `lids::close`. Gets and returns raw
/// pixels, returned after the color and the ends of the lashes of every eye.
#[tauri::command(async)]
pub fn closed_eyes(request: tauri::ipc::Request) -> Result<tauri::ipc::Response> {
    let wrong = || Problem::from(std::io::Error::from(std::io::ErrorKind::InvalidData));
    let tauri::ipc::InvokeBody::Raw(pixels) = request.body() else { return Err(wrong()) };
    let eyes = request.headers().get("eyes").and_then(|e| serde_json::from_slice::<Eyes>(e.as_bytes()).ok());
    let Eyes { area, eyes } = eyes.ok_or_else(wrong)?;
    let part = RgbaImage::from_raw(area[2], area[3], pixels.clone()).ok_or_else(wrong)?;
    let (face, lashes) = lids::close(&part, area, &eyes);
    let numbers = lashes.iter().flat_map(|l| l.color.into_iter().chain(l.ends));
    let mut bytes: Vec<u8> = numbers.flat_map(|n| (n as f32).to_le_bytes()).collect();
    bytes.extend_from_slice(&face);
    Ok(tauri::ipc::Response::new(bytes))
}

/// Makes every version move that was never set up.
#[tauri::command(async)]
pub fn find_all_motion(progress: Channel<f64>, session: State<Session>) -> Result<Vec<SetUp>> {
    session.project()?.find_all(&Models::load()?, |part| {
        let _ = progress.send(part);
    })
}

/// `hair` is a PNG, white where hair was painted.
#[tauri::command(async)]
pub fn save_motion(key: String, motion: Motion, hair: Vec<u8>, session: State<Session>) -> Result<()> {
    session.project()?.save_motion(&key, motion, &image::load_from_memory(&hair)?.into_luma8())
}

/// Copies the body, the eyes, the hair, an accessory or the cigarette of a version to others of the same pose. Returns the keys of
/// those where its spot was not found.
#[tauri::command(async)]
pub fn copy_to_versions(
    key: String, what: What, to: Vec<String>, progress: Channel<f64>, session: State<Session>,
) -> Result<Vec<String>> {
    let mut copied = lock(&session.copied);
    copied.clear();
    let (kept, missing) = session.project()?.copy(&key, what, &to, |part| {
        let _ = progress.send(part);
    })?;
    *copied = kept;
    Ok(missing)
}

/// Takes the last copy back.
#[tauri::command(async)]
pub fn take_back_copy(session: State<Session>) -> Result<()> {
    let mut copied = lock(&session.copied);
    session.project()?.take_back(&copied)?;
    copied.clear();
    Ok(())
}

#[tauri::command(async)]
pub fn remove_version(key: String, session: State<Session>) -> Result<()> {
    session.project()?.remove(&key)
}

/// Removed characters and pictures from before an edit, the newest first.
#[tauri::command(async)]
pub fn removed(session: State<Session>) -> Result<Vec<Removed>> {
    session.project()?.removed()
}

/// Brings one of them back. Returns the key of the version.
#[tauri::command(async)]
pub fn restore(name: String, session: State<Session>) -> Result<String> {
    // It shows the picture from before
    *lock(&session.edit) = None;
    session.project()?.restore(&name)
}

/// Opens the folder of a version, or the inbox.
#[tauri::command(async)]
pub fn show_folder(key: Option<String>, session: State<Session>) -> Result<()> {
    let p = session.project()?;
    let folder = match key {
        Some(key) => p.version(&key)?.folder,
        None => p.inbox(),
    };
    tauri_plugin_opener::open_path(folder, None::<&str>).map_err(|e| Problem::new("unexpected", e))
}

/// Quick PNG for the window; the files in the project are compressed better.
fn png(im: DynamicImage) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    let encoder = PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Sub);
    encoder.write_image(im.as_bytes(), im.width(), im.height(), im.color().into())?;
    Ok(out.into_inner())
}

fn picture(path: &str, session: &Session) -> Result<(String, Vec<u8>)> {
    let file = |path: &Path| -> Result<(String, Vec<u8>)> {
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let kind = if ext == "jpg" { "jpeg".into() } else { ext };
        Ok((format!("image/{kind}"), fs::read(path).at(path)?))
    };
    let made = |im: DynamicImage| Ok(("image/png".to_owned(), png(im)?));
    let decoded = |name| percent_encoding::percent_decode_str(name).decode_utf8_lossy();
    if let Some(name) = path.strip_prefix("wallpaper/") {
        let name = decoded(name);
        return made(library::project(&session.library()?, &name)?.small()?.into());
    }
    if let Some(name) = path.strip_prefix("font/") {
        // Of the clock. They belong to Wallpaper Engine
        let file = library::fonts().zip(["Segment7Standard.otf", "RobotoMono-Regular.ttf"].into_iter().find(|f| *f == name));
        let path = file.map(|(folder, name)| folder.join(name)).ok_or_else(|| Problem::new("gone", name))?;
        return Ok(("application/octet-stream".into(), fs::read(&path).at(&path)?));
    }
    if let Some(name) = path.strip_prefix("photo/") {
        let photo = cutout::open(&session.project()?.photo_file(&decoded(name))?)?;
        return made(DynamicImage::from(photo).thumbnail(320, 180));
    }
    if let Some(key) = path.strip_prefix("version/") {
        return file(&session.project()?.version(key)?.picture());
    }
    if let Some((what, key)) = path.split_once('/').filter(|(what, _)| ["worn", "bare", "free"].contains(what)) {
        let v = session.project()?.version(key)?;
        if v.info.accessories.is_empty() {
            return file(&v.picture());
        }
        return made(match what {
            "worn" => v.worn()?,
            "bare" => v.uncovered()?,
            // Nothing hides the eyes
            _ => {
                let covering = v.motion()?.map_or(Ok(Vec::new()), |m| v.covering(&m.eyes))?;
                v.wearing(cutout::open(&v.picture())?, |a| a.on && !covering.contains(&a.id))?
            }
        }.into());
    }
    if let Some((id, key)) = path.strip_prefix("accessory/").and_then(|rest| rest.split_once('/')) {
        let id = id.parse().map_err(|_| no_picture())?;
        return made(session.project()?.version(key)?.accessory(id)?.alone().into());
    }
    if let Some((id, key)) = path.strip_prefix("instead/").and_then(|rest| rest.split_once('/')) {
        let id = id.parse().map_err(|_| no_picture())?;
        return made(session.project()?.version(key)?.accessory(id)?.instead().into());
    }
    if let Some((id, key)) = path.strip_prefix("painted/").and_then(|rest| rest.split_once('/')) {
        let id = id.parse().map_err(|_| no_picture())?;
        return made(session.project()?.version(key)?.accessory(id)?.painted().into());
    }
    if path == "painted-before" {
        return made(lock(&session.painted).clone().ok_or_else(no_picture)?.into());
    }
    if let Some(what) = path.strip_prefix("compare/") {
        let comparison = lock(&session.comparison);
        let c = comparison.as_ref().ok_or_else(no_picture)?;
        // Numbers up to 65535 in red and green
        let things = |all: &[u16]| {
            let mut out = image::RgbImage::new(c.compared.picture.width(), c.compared.picture.height());
            out.pixels_mut().zip(all).for_each(|(p, n)| p.0[..2].copy_from_slice(&n.to_le_bytes()));
            made(out.into())
        };
        return match what {
            "picture" => made(c.compared.picture.clone().into()),
            "other" => made(c.compared.other.clone().into()),
            "things" => things(&c.compared.things[0]),
            "other-things" => things(&c.compared.things[1]),
            _ => Err(no_picture()),
        };
    }
    if let Some(key) = path.strip_prefix("hair/") {
        return made(session.project()?.version(key)?.hair()?.into());
    }
    if let Some(key) = path.strip_prefix("pose-hair/") {
        let p = session.project()?;
        let hair = p.pose_motion(&p.version(key)?)?.map(|(_, hair)| hair);
        return made(hair.unwrap_or_else(|| image::GrayImage::new(1, 1)).into());
    }
    if let Some(key) = path.strip_prefix("found-hair/") {
        let hair = lock(&session.found).as_ref().filter(|(of, _)| of == key).map(|(_, hair)| hair.clone());
        return made(hair.unwrap_or_else(|| GrayImage::new(1, 1)).into());
    }
    if let Some(key) = path.strip_prefix("small/") {
        let v = session.project()?.version(key)?;
        return made(DynamicImage::from(v.complete()?).thumbnail(96, 96));
    }
    if let Some(name) = path.strip_prefix("removed/") {
        let v = session.project()?.removed_version(&decoded(name))?;
        return made(DynamicImage::from(v.complete()?).thumbnail(128, 128));
    }
    if let Some(kind) = path.strip_prefix("item/") {
        let item = items::sprite(kind).ok_or_else(no_picture)?;
        return Ok(("image/png".to_owned(), item.png.to_vec()));
    }
    if let Some(path) = path.strip_prefix("edit/") {
        let edit = lock(&session.edit);
        let e = edit.as_ref().ok_or_else(no_picture)?;
        return match (path, &e.recut, &e.most) {
            ("cutout", Some((alpha, _)), _) | ("plain", _, Some(alpha)) => made(cutout::join(&e.part.plain, alpha).into()),
            ("cutout", None, _) => made(e.picture.clone().into()),
            ("plain", ..) => made(e.part.plain.clone().into()),
            _ => Err(no_picture()),
        };
    }
    let work = lock(&session.work);
    let w = work.as_ref().ok_or_else(no_picture)?;
    match (path, &w.part, &w.cutout) {
        ("source", ..) => file(&w.path),
        ("plain", Some(part), _) => made(part.plain.clone().into()),
        ("cutout", Some(part), Some(alpha)) => made(cutout::join(&part.plain, alpha).into()),
        _ => Err(no_picture()),
    }
}

/// `pictures://localhost/...`: the pictures shown in the window.
pub fn pictures<R: Runtime>(context: UriSchemeContext<'_, R>, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    let app = context.app_handle().clone();
    std::thread::spawn(move || {
        let path = request.uri().path().trim_start_matches('/');
        let answer = match picture(path, &app.state::<Session>()) {
            // The Motion page also reads the pixels, and the window has another address than the pictures
            Ok((kind, data)) => Response::builder()
                .header(header::CONTENT_TYPE, kind)
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                .body(data),
            Err(problem) => Response::builder().status(404).body(problem.to_string().into_bytes()),
        };
        if let Ok(answer) = answer {
            responder.respond(answer);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_with_the_same_name_stay_apart() {
        let folder = tempfile::tempdir().unwrap();
        let name = |data: &[u8]| free_name(folder.path(), "image.png", data).file_name().unwrap().to_owned();
        assert_eq!(name(b"one"), "image.png");
        fs::write(folder.path().join("image.png"), "one").unwrap();
        assert_eq!((name(b"one"), name(b"two")), ("image.png".into(), "image (2).png".into()));
        fs::write(folder.path().join("image (2).png"), "two").unwrap();
        assert_eq!((name(b"two"), name(b"three")), ("image (2).png".into(), "image (3).png".into()));
    }
}
