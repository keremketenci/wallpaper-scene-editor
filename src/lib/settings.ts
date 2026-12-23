import { GRID } from "@/lib/screen";

export type Theme = "light" | "dark" | "system";
export type Language = "en" | "tr";

export interface Settings {
  theme: Theme;
  language: Language;
  /** Look for a new app version on GitHub at start. */
  checkUpdates: boolean;
  /** Grid and middle lines where a character is placed. */
  grid: boolean;
  /** Squares across the screen. */
  gridColumns: number;
  /** Go on without Real-ESRGAN, do not offer it at start. */
  enlargerSkipped: boolean;
}

export const THEMES: Theme[] = ["light", "dark", "system"];
export const LANGUAGES: Language[] = ["en", "tr"];

// Each language is displayed in its own language
export const LANGUAGE_NAMES: Record<Language, string> = {
  en: "English",
  tr: "Türkçe",
};

const STORAGE_KEY = "app-settings";

function detectLanguage(): Language {
  const deviceLanguage = navigator.language.toLowerCase();
  return deviceLanguage.startsWith("tr") ? "tr" : "en";
}

function getDefaultSettings(): Settings {
  return {
    theme: "system",
    language: detectLanguage(),
    checkUpdates: true,
    grid: true,
    gridColumns: GRID.normal,
    enlargerSkipped: false,
  };
}

function validColumns(n: unknown): n is number {
  return typeof n === "number" && n >= GRID.min && n <= GRID.max && n % GRID.step === 0;
}

export function loadSettings(): Settings {
  const defaults = getDefaultSettings();
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return defaults;
    const parsed = JSON.parse(raw) as Partial<Settings>;
    // Ignore invalid stored values and fall back to defaults
    return {
      theme: THEMES.includes(parsed.theme as Theme)
        ? (parsed.theme as Theme)
        : defaults.theme,
      language: LANGUAGES.includes(parsed.language as Language)
        ? (parsed.language as Language)
        : defaults.language,
      checkUpdates: parsed.checkUpdates !== false,
      grid: parsed.grid !== false,
      gridColumns: validColumns(parsed.gridColumns) ? parsed.gridColumns : defaults.gridColumns,
      enlargerSkipped: parsed.enlargerSkipped === true,
    };
  } catch {
    return defaults;
  }
}

export function saveSettings(settings: Settings): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
  } catch {
    // Storage may be unavailable; fail silently
  }
}

export function systemPrefersDark(): boolean {
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
}

export function applyTheme(theme: Theme): void {
  const isDark = theme === "dark" || (theme === "system" && systemPrefersDark());
  const root = document.documentElement;
  root.classList.toggle("dark", isDark);
  root.style.colorScheme = isDark ? "dark" : "light";
}
