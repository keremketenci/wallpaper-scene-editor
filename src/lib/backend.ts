import { Channel, convertFileSrc, invoke } from "@tauri-apps/api/core";
import type { TFunction } from "i18next";

// Mirrors the types in src-tauri/src/commands.rs, cutout.rs, display.rs, motion.rs, photos.rs, project.rs and removed.rs

export type Size = "full" | "legs" | "fill";
export type Background = "clear" | "green" | "flat" | "busy";
export type Point = [number, number];
/** Red, green, blue, 0 to 255. */
export type Color = [number, number, number];

/** Centre of a picture on the 1920x1080 screen (y points up) and its scale. */
export interface Place {
  x: number;
  y: number;
  scale: number;
}

/** One selectable picture. */
export interface Version {
  /** The names of its folders. Changes with the name of the version, `id` does not. */
  key: string;
  id: number;
  label: string;
  character: string;
  pose: string;
  version: string;
  /** It moves or was set up to move. */
  motion: boolean;
  /** The default character: it is there when the wallpaper is used for the first time. */
  start: boolean;
  /** Shown when its character is picked. */
  first: boolean;
}

/** Something added to a character, in pixels of its finished picture, see items.rs. */
export interface Item {
  kind: string;
  /** The end in the mouth of a cigarette. */
  x: number;
  y: number;
  length: number;
  /** Degrees, clockwise; 0 points to the right. */
  angle: number;
  thickness: number;
  /** Shown until that is changed in Wallpaper Engine. */
  on: boolean;
}

/** Something a version wears that can be taken off, see accessories.rs. */
export interface Accessory {
  id: number;
  name: string;
  /** Worn until that is changed in Wallpaper Engine. */
  on: boolean;
  /** Left, top, width and height, in pixels of the finished picture. */
  area: [number, number, number, number];
  moved: Point;
  scale: number;
  /** The picture of the version was drawn with it. */
  drawn: boolean;
  /** Cannot be taken off, only its color can be changed. Only from an older version of this program. */
  fixed?: boolean;
  /**
   * Set if it can have another color: the one it was drawn in, and the one it has at first. Only from an
   * older version of this program.
   */
  paint?: { own: Color; color: Color };
  /** What it was cut out of. Only the backend reads it. */
  made?: unknown;
  /** Those with a higher number lie over the others, with the same one it is the one that was added later. */
  layer?: number;
}

/** An accessory that is painted again. */
export interface Reopened {
  width: number;
  height: number;
  /** The version itself has it, not the second picture. */
  drawn: boolean;
  /** The second picture is not known anymore, so it only shows what was cut out. */
  missing: boolean;
}

/** Left, top, width and height. */
export type Area = [number, number, number, number];

/** What a version is compared with. */
export type Second = { version: string } | { file: string };

/** A wallpaper in the list. */
/** Width and height of a scene. */
export type SceneSize = [number, number];
/** The sizes a wallpaper can have, as in `sizes.rs`. */
export const SCENE_SIZES: SceneSize[] = [
  [1920, 1080],
  [2560, 1440],
  [3840, 2160],
];
export const sizeText = (size: SceneSize) => size.join("x");

export interface Wallpaper {
  /** Name of its folder. */
  name: string;
  title: string;
  pictures: number;
  background: Color;
  /** Width and height of the scene, null if that is unknown. */
  size: SceneSize | null;
  /** Shows up in Wallpaper Engine; null if that is not installed. */
  linked: boolean | null;
}

/** What can be moved on the screen besides the character. */
export type Movable = "clock" | "media" | "heart";
/** A list has texts. */
export type DisplayValue = boolean | number | string | Color;

/** A setting of the clock, the heart and so on, by its name in Wallpaper Engine. */
export interface DisplaySetting {
  type: "bool" | "slider" | "combo" | "color";
  value: DisplayValue;
  min: number | null;
  max: number | null;
  step: number | null;
  options: string[];
}

/** "Position X" and "Position Y" from 0 to 100: there the part touches the edges of the screen, y points up. */
export type DisplayPlaces = Partial<Record<Movable, Point>>;

/** What is on the screen besides the characters. Only what this wallpaper has. */
export interface Display {
  settings: Record<string, DisplaySetting>;
  places: DisplayPlaces;
}

/** What a new wallpaper starts with, `copy` has the name of another one. */
export type StartWith = "empty" | "characterStage" | { copy: string };

/** The wallpaper that is open. */
export interface Overview {
  root: string;
  title: string;
  /** The scene has cigarette smoke. */
  smoke: boolean;
  display: Display;
  background: Color;
  inbox: string[];
  versions: Version[];
}

export interface Picture {
  width: number;
  height: number;
  background: Background;
  limit: number;
  size: Size;
  /** Clearly smaller than the finished picture, so enlarging makes it sharper. */
  small: boolean;
}

/** What the buttons for the place of a picture need to know about it. */
export interface Shape {
  /** Column of the centre of visual mass. */
  center: number;
  /** What can be seen: left, top, right and bottom. */
  seen: [number, number, number, number];
}

export interface Cut extends Shape {
  width: number;
  height: number;
  crop: [number, number, number, number];
  factor: number;
  /** Sharp with Real-ESRGAN; softer if that is missing or does not work here; plain if not wanted. */
  how: "sharp" | "missing" | "failed" | "plain";
}

export interface Details extends Shape {
  width: number;
  height: number;
  place: Place;
  /** The picture was drawn with a cigarette that is a layer of its own in the wallpaper. */
  cutOut: boolean;
  /** Where smoke starts if the cigarette is part of the picture. In pixels of the finished picture. */
  tip: Point | null;
  items: Item[];
  /** How strong the smoke is at first, up to 1. */
  smoke: number;
  accessories: Accessory[];
}

/** The picture of a version that is being edited; its crop stays as it is. */
export interface Editing extends Cut {
  background: Background;
  limit: number;
}

/** A brush line, in pixels of the original picture. */
export interface Stroke {
  erase: boolean;
  radius: number;
  points: Point[];
}

export interface Names {
  character: string;
  pose: string;
  version: string;
}

/** Something that can be brought back. */
export interface Removed {
  name: string;
  label: string;
  /** The picture of a version that is still there, from before an edit. */
  edit: boolean;
  /** Milliseconds since 1970. */
  time: number;
}

/** What a photo shows. */
export interface Shot {
  key: string;
  place: Place;
  color: Color;
}

/** A photo in the folder of the wallpaper. */
export interface SavedPhoto {
  name: string;
  /** The version it shows; null if it cannot be changed. */
  key: string | null;
  /** Milliseconds since 1970. */
  modified: number;
}

/** An eye of a character that blinks, in pixels of its finished picture. */
export interface Eye {
  corners: [Point, Point];
  top: Point;
  bottom: Point;
}

/** 1 is normal, 0 is off. */
export interface MotionPart {
  strength: number;
  speed: number;
}

/** How a character moves, see motion.rs. */
export interface Motion {
  /** Off: it stands still, but everything is kept for later. */
  on: boolean;
  feet: Point;
  waist: Point;
  chest: Point;
  /** Half of the rib cage. */
  width: number;
  /** Where the line across it points to, in radians. None: at a right angle to the spine. */
  angle?: number | null;
  neck: Point;
  /** Where the neck meets the head. None: the neck is as straight as the body. */
  head?: Point | null;
  /** Between the legs, if these have points of their own. */
  knees?: Point | null;
  hips?: Point | null;
  sway: MotionPart;
  /** Hips and knees. */
  legs: MotionPart;
  breathing: MotionPart;
  /** Sway, legs and breathing always have the same rhythm instead of a random one. */
  steady: boolean;
  /** `length`: from `top` to the tips. `waves` run through the hair. */
  hair: (MotionPart & { top: Point; length: number; waves: number }) | null;
  eyes: Eye[];
  /** `pause`: how long the eyes stay open. `lash`: thickness of the lashes, compared to the open eye. */
  blink: { speed: number; pause: number; lash: number };
}

/** What the program is not sure about, so the user should have a look. */
export type Unsure = "body" | "eyes" | "hair";

/** Something that is downloaded with a button. */
export interface DownloadInfo {
  ready: boolean;
  pages: string[];
  folder: string;
  size: number;
}

let last: Promise<unknown> = Promise.resolve();
/**
 * The backend answers calls at the same time, and has only one comparison. One after the other, closing the one
 * before cannot close the one that was opened after it.
 */
function inOrder<T>(call: () => Promise<T>): Promise<T> {
  const answer = last.then(call);
  last = answer.catch(() => {});
  return answer;
}

/** What is copied to other versions, an accessory by its number. */
export type CopiedPart = "body" | "eyes" | "hair" | "cigarette" | { accessory: number };

export const backend = {
  enlargerInfo: () => invoke<DownloadInfo>("enlarger_info"),
  installEnlarger: (onProgress: (part: number) => void) =>
    invoke<void>("install_enlarger", { progress: new Channel(onProgress) }),
  finderInfo: () => invoke<DownloadInfo>("finder_info"),
  installFinder: (onProgress: (part: number) => void) =>
    invoke<void>("install_finder", { progress: new Channel(onProgress) }),
  openLibrary: (folder: string | null, chosen: boolean) =>
    invoke<{ library: string; project: string | null } | null>("open_library", { folder, chosen }),
  wallpapers: () => invoke<Wallpaper[]>("wallpapers"),
  createWallpaper: (title: string, start: StartWith, size: SceneSize) =>
    invoke<string>("create_wallpaper", { title, start, size }),
  changeWallpaperSize: (name: string, size: SceneSize) => invoke<void>("change_wallpaper_size", { name, size }),
  copyWallpaper: (name: string, size: SceneSize) => invoke<string>("copy_wallpaper", { name, size }),
  linkWallpaper: (name: string) => invoke<void>("link_wallpaper", { name }),
  openWallpaper: (name: string) => invoke<void>("open_wallpaper", { name }),
  closeWallpaper: () => invoke<void>("close_wallpaper"),
  overview: () => invoke<Overview>("overview"),
  importPicture: (path: string) => invoke<string>("import_picture", { path }),
  openPicture: (name: string) => invoke<Picture>("open_picture", { name }),
  /** Whether the open picture has no background, if the program got that wrong. */
  setTransparent: (clear: boolean) => invoke<Picture>("set_transparent", { clear }),
  cut: (size: Size, limit: number, shadow: boolean, sharpen: boolean) =>
    invoke<Cut>("cut", { size, limit, shadow, sharpen }),
  suggestPlace: (character: string, pose: string, size: Size) =>
    invoke<Place>("suggest_place", { character, pose, size }),
  addVersion: (names: Names, tip: Point | null, items: Item[], smoke: number, strokes: Stroke[], place: Place) =>
    invoke<string>("add_version", { names, tip, items, smoke, strokes, place }),
  versionDetails: (key: string) => invoke<Details>("version_details", { key }),
  /** null stays as it is. Returns the key, which follows the name of the version. */
  changeVersion: (key: string, version: string | null, label: string | null, place: Place | null) =>
    invoke<string>("change_version", { key, version, label, place }),
  editVersion: (key: string) => invoke<Editing>("edit_version", { key }),
  recut: (limit: number, shadow: boolean) => invoke<Shape>("recut", { limit, shadow }),
  saveEdit: (key: string, strokes: Stroke[], tip: Point | null, items: Item[], smoke: number) =>
    invoke<void>("save_edit", { key, strokes, tip, items, smoke }),
  saveItems: (key: string, tip: Point | null, items: Item[], smoke: number) =>
    invoke<void>("save_items", { key, tip, items, smoke }),
  /** The results are the pictures `compare/picture` and `compare/other`, with `compare/things` and `compare/other-things`. */
  comparePictures: (key: string, second: Second) =>
    inOrder(() => invoke<{ width: number; height: number; sharp: boolean }>("compare_pictures", { key, second })),
  /** `chosen` has a byte for every pixel of the area, 255 where it is. Returns four numbers and raw pixels, see commands.rs. */
  tryAccessory: (chosen: Uint8Array, area: Area, drawn: boolean) =>
    invoke<ArrayBuffer>("try_accessory", chosen, { headers: { chosen: JSON.stringify({ area, drawn }) } }),
  /** Adds what was tried last. */
  /** What was painted is the picture `painted-before` then; the rest is like after `comparePictures`. */
  reopenAccessory: (key: string, id: number) => inOrder(() => invoke<Reopened>("reopen_accessory", { key, id })),
  /** `id`: it takes the place of this one. */
  addAccessory: (name: string, on: boolean, id: number | null) => invoke<void>("add_accessory", { name, on, id }),
  closeComparison: () => inOrder(() => invoke<void>("close_comparison")),
  /** All of a version; those that are missing are taken out. */
  makeDefault: (key: string, start: boolean) => invoke<void>("make_default", { key, start }),
  saveAccessories: (key: string, accessories: Accessory[]) => invoke<void>("save_accessories", { key, accessories }),
  /** null if it was never set up. */
  motion: (key: string) => invoke<Motion | null>("motion", { key }),
  /** The face with closed eyes, from raw pixels. See `aroundEyes` and `closedEyes` in motion.ts. */
  closedEyes: (area: number[], eyes: Eye[], part: Uint8Array) =>
    invoke<ArrayBuffer>("closed_eyes", part, { headers: { eyes: JSON.stringify({ area, eyes }) } }),
  /** From another version of the same pose, null if there is none that moves. */
  poseMotion: (key: string) => invoke<Motion | null>("pose_motion", { key }),
  /** Looks for it on the picture. The hair is the picture `found-hair/<key>`. */
  findMotion: (key: string) => invoke<{ motion: Motion; unsure: Unsure[] }>("find_motion", { key }),
  /** Makes all move that were never set up. */
  findAllMotion: (onProgress: (part: number) => void) =>
    invoke<{ key: string; unsure: Unsure[] }[]>("find_all_motion", { progress: new Channel(onProgress) }),
  /** `hair` is a PNG, white where hair was painted. */
  saveMotion: (key: string, motion: Motion, hair: number[]) =>
    invoke<void>("save_motion", { key, motion, hair }),
  /** Copies something to other versions of the pose. Returns the keys of those where its spot was not found. */
  copyToVersions: (key: string, what: CopiedPart, to: string[], onProgress: (part: number) => void) =>
    invoke<string[]>("copy_to_versions", { key, what, to, progress: new Channel(onProgress) }),
  /** Takes the last copy back. */
  takeBackCopy: () => invoke<void>("take_back_copy"),
  /** Only what was changed. */
  saveDisplay: (changes: { settings: Record<string, DisplayValue>; places: DisplayPlaces }) =>
    invoke<void>("save_display", { changes }),
  photos: () => invoke<SavedPhoto[]>("photos"),
  photo: (name: string) => invoke<Shot & { width: number }>("photo", { name }),
  /** `replace` is the name of the photo that is changed. Returns the path of the photo. */
  savePhoto: (shot: Shot, width: number, replace: string | null) =>
    invoke<string>("save_photo", { shot, width, replace }),
  removeVersion: (key: string) => invoke<void>("remove_version", { key }),
  /** The newest first. */
  removed: () => invoke<Removed[]>("removed"),
  /** Returns the key of the version. */
  restore: (name: string) => invoke<string>("restore", { name }),
  showFolder: (key: string | null) => invoke<void>("show_folder", { key }),
};

/**
 * Address of a picture made by the backend: source, plain, cutout, edit/plain, edit/cutout, version/<key>,
 * worn/<key> (with what it wears at first), bare/<key> (without all of that), free/<key> (worn, but nothing hides
 * the eyes), accessory/<id>/<key>, instead/<id>/<key> (what of the picture it takes the place of), painted/<id>/<key>
 * (where its color can change), compare/<picture, other, things or other-things> (the number of the thing on every pixel, in red and green),
 * small/<key>, removed/<name>, hair/<key>, pose-hair/<key>, found-hair/<key>, item/<kind>, photo/<name>, wallpaper/<name>, font/<file>.
 */
export function pictureUrl(path: string, revision?: number): string {
  return convertFileSrc("", "pictures") + path + (revision === undefined ? "" : `?${revision}`);
}

let revisions = 0;
/**
 * A new number for the address of a picture that may have changed. The browser remembers the ones it has
 * seen, so no two parts of the program may count on their own.
 */
export const nextRevision = () => ++revisions;

/** `pixels`: they will be read, not only shown. */
export async function loadImage(url: string, pixels = false): Promise<HTMLImageElement> {
  const image = new Image();
  if (pixels) image.crossOrigin = "anonymous";
  image.src = url;
  await image.decode();
  return image;
}

/** Text for an error of the backend (`Problem`) or anything else that was thrown. */
export function problemText(error: unknown, t: TFunction): string {
  const problem = error as { code?: string; detail?: string } | null;
  const detail = problem?.detail ?? String(error);
  return t([`problems.${problem?.code}`, "problems.unexpected"], { detail });
}
