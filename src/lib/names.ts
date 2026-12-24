import type { Names, Version } from "@/lib/backend";

const TURKISH: Record<string, string> = { ı: "i", ç: "c", ğ: "g", ö: "o", ş: "s", ü: "u", "\u0307": "" };

/** Folder name of a typed name. The backend decides (`slug` in project.rs), this one compares names. */
export function slug(text: string): string {
  return text
    .toLowerCase()
    .replace(/[ıçğöşü\u0307]/g, (c) => TURKISH[c])
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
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

/** Name in Wallpaper Engine's list, like `auto_label` in project.rs. */
export function autoLabel({ character, pose, version }: Names): string {
  const extra = slug(version) === "original" ? "" : `, ${version[0].toLowerCase()}${version.slice(1)}`;
  return `${character}: ${pose}${extra}`;
}
