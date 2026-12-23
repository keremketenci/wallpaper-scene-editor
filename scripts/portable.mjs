// Puts the finished program and portable.txt into the folder "portable", or into the one given:
// npm run app -- "C:\\Tools\\Wallpaper Scene Editor"
import { copyFileSync, mkdirSync } from "node:fs";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");
const to = path.resolve(root, process.argv[2] ?? "portable");
const exe = path.join(to, "Wallpaper Scene Editor.exe");
try {
  mkdirSync(to, { recursive: true });
  copyFileSync(path.join(root, "src-tauri/target/release/wallpaper-scene-editor.exe"), exe);
  copyFileSync(path.join(root, "packaging/portable.txt"), path.join(to, "portable.txt"));
  console.log(`Ready: ${exe}`);
} catch (error) {
  if (error.code !== "EBUSY" && error.code !== "EPERM") throw error;
  console.error("Close Wallpaper Scene Editor first, then run this again.");
  process.exit(1);
}
