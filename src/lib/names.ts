import type { Names, Version } from "@/lib/backend";

const TURKISH: Record<string, string> = { ı: "i", ç: "c", ğ: "g", ö: "o", ş: "s", ü: "u", "\u0307": "" };

/** Longest name that can be typed, so that the paths of the files do not get too long. */
export const LONGEST_NAME = 40;

/** Folder name of a typed name. The backend decides (`slug` in project.rs), this one compares names. */
export function slug(text: string): string {
  const small = text.trim().toLowerCase();
  let name = small
    .replace(/[ıçğöşü\u0307]/g, (c) => TURKISH[c])
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
  if (/[^\0-\u024f]/u.test(small.replace(/[^\p{Alphabetic}\p{N}]/gu, ""))) {
    // Letters of other alphabets: FNV-1a
    let number = 0x811c9dc5;
    for (const byte of new TextEncoder().encode(small)) number = Math.imul(number ^ byte, 0x01000193);
    name += (name && "-") + (number >>> 0).toString(16).padStart(8, "0");
  }
  return /^(con|prn|aux|nul|com\d|lpt\d)$/.test(name) ? `${name}-x` : name;
}

/** Typed names, in the spelling already used if only capitals or punctuation differ. */
export function knownSpelling(names: Names, versions: Version[]): Names {
  const typed = {
    character: names.character.trim(),
    pose: names.pose.trim(),
    version: names.version.trim(),
  };
  const same = versions.filter((v) => slug(v.character) === slug(typed.character));
  return {
    character: same[0]?.character ?? typed.character,
    pose: same.find((v) => slug(v.pose) === slug(typed.pose))?.pose ?? typed.pose,
    version: typed.version,
  };
}

/** The first spelling of each name. */
const once = (names: string[]) => names.filter((name, i) => names.findIndex((n) => slug(n) === slug(name)) === i);

/** Names of versions to choose from: those of this character, and those of all others. Without what this pose has. */
export function versionNames({ character, pose }: Omit<Names, "version">, versions: Version[]): { known: string[]; others: string[] } {
  const [own, foreign] = [true, false].map((own) =>
    versions.filter((v) => (slug(v.character) === slug(character)) === own).map((v) => v.version),
  );
  const taken = versions.filter((v) => slug(v.character) === slug(character) && slug(v.pose) === slug(pose));
  const free = (name: string) => !taken.some((v) => slug(v.version) === slug(name));
  const known = once(["Original", ...own]);
  return {
    known: known.filter(free),
    others: once([...known, ...foreign]).slice(known.length).filter(free),
  };
}

/** Name in Wallpaper Engine's list, like `auto_label` in project.rs. */
export function autoLabel({ character, pose, version }: Names): string {
  const extra = slug(version) === "original" ? "" : `, ${version[0].toLowerCase()}${version.slice(1)}`;
  return `${character}: ${pose}${extra}`;
}
