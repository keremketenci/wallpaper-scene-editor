import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useTranslation } from "react-i18next";
import { useConfirm } from "@/components/Confirm";
import { backend, problemText, type Overview, type Wallpaper } from "@/lib/backend";

/** What would be lost by closing the window or the wallpaper. */
interface Guard {
  /** The pages that are changing something right now. */
  busy: Set<string>;
  adding: boolean;
  editing: boolean;
  /** Motion that is not saved. */
  moving: boolean;
  /** The page Display. */
  arranging: boolean;
}

interface ProjectContextValue {
  /** The folder with the wallpapers, null while loading or if it is not known. */
  library: string | null;
  wallpapers: Wallpaper[];
  /** The wallpaper that is open. */
  overview: Overview | null;
  loading: boolean;
  error: string | null;
  /** Counts up when pictures of versions may have changed. */
  revision: number;
  /** Reads the open wallpaper again. */
  reload: () => Promise<Overview | null>;
  /** Reads the list of wallpapers again. */
  refresh: () => Promise<void>;
  openWallpaper: (name: string) => Promise<void>;
  /** Back to the list. */
  closeWallpaper: () => Promise<void>;
  chooseFolder: () => Promise<void>;
  /** Asks before unfinished work is lost by closing the program. */
  mayClose: () => Promise<boolean>;
  guard: RefObject<Guard>;
  /** The page that copied something to other versions last, as long as that can be taken back. */
  copied: string | null;
  setCopied: (page: string | null) => void;
}

const ProjectContext = createContext<ProjectContextValue | null>(null);
const STORAGE_KEY = "project-folder";
const nothing = (): Guard => ({ busy: new Set(), adding: false, editing: false, moving: false, arranging: false });

export function ProjectProvider({ children }: { children: ReactNode }) {
  const { t } = useTranslation();
  const confirm = useConfirm();
  const [library, setLibrary] = useState<string | null>(null);
  const [wallpapers, setWallpapers] = useState<Wallpaper[]>([]);
  const [overview, setOverview] = useState<Overview | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);
  const guard = useRef<Guard>(nothing());
  const [copied, setCopied] = useState<string | null>(null);

  const reload = useCallback(async () => {
    try {
      const next = await backend.overview();
      setOverview(next);
      setRevision((n) => n + 1);
      setError(null);
      return next;
    } catch (e) {
      setError(problemText(e, t));
      return null;
    }
  }, [t]);

  const refresh = useCallback(async () => {
    try {
      setWallpapers(await backend.wallpapers());
      setRevision((n) => n + 1);
      setError(null);
    } catch (e) {
      setError(problemText(e, t));
    }
  }, [t]);

  const openWallpaper = useCallback(
    async (name: string) => {
      try {
        await backend.openWallpaper(name);
        setCopied(null);
        await reload();
      } catch (e) {
        setError(problemText(e, t));
      }
    },
    [reload, t],
  );

  const start = useCallback(
    async (folder: string | null, chosen: boolean) => {
      try {
        const found = await backend.openLibrary(folder, chosen);
        if (found) {
          localStorage.setItem(STORAGE_KEY, found.library);
          setOverview(null);
          guard.current = nothing();
          await refresh();
          setLibrary(found.library);
          if (found.project) await openWallpaper(found.project);
        }
      } catch (e) {
        setError(problemText(e, t));
      }
      setLoading(false);
    },
    [refresh, openWallpaper, t],
  );

  /** Asks before unfinished work is lost. */
  const ask = useCallback(
    async (title: string, action: string) => {
      const { busy, adding, editing, moving, arranging } = guard.current;
      if (busy.size) return false; // never stop in the middle of a change
      if (!adding && !editing && !moving && !arranging) return true;
      const text = adding ? "close.adding" : editing || moving ? "close.editing" : "close.arranging";
      return confirm({ title: t(title), text: t(text), action: t(action) });
    },
    [confirm, t],
  );
  const mayLeave = () => ask("close.wallpaper", "close.leave");
  const mayClose = useCallback(() => ask("close.title", "close.action"), [ask]);

  const closeWallpaper = async () => {
    if (!(await mayLeave())) return;
    await backend.closeWallpaper();
    await refresh();
    setOverview(null);
    guard.current = nothing();
  };

  const started = useRef(false);
  useEffect(() => {
    if (started.current) return;
    started.current = true;
    void start(localStorage.getItem(STORAGE_KEY), false);
  }, [start]);

  const chooseFolder = async () => {
    if (!(await mayLeave())) return;
    const folder = await open({
      directory: true,
      title: t("project.choose"),
      defaultPath: library ?? undefined,
    });
    if (folder) await start(folder, true);
  };

  // Pictures are put into the inbox while the window is in the background
  const read = overview ? reload : library ? refresh : null;
  useEffect(() => {
    if (!read) return;
    const onFocus = () => {
      if (!guard.current.busy.size) void read();
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [read]);

  useEffect(() => {
    const unlisten = getCurrentWindow().onCloseRequested(async (event) => {
      const { busy, adding, editing, moving, arranging } = guard.current;
      if (!busy.size && !adding && !editing && !moving && !arranging) return;
      event.preventDefault();
      if (await mayClose()) await getCurrentWindow().destroy();
    });
    return () => void unlisten.then((stop) => stop());
  }, [mayClose]);

  return (
    <ProjectContext.Provider
      value={{
        library,
        wallpapers,
        overview,
        loading,
        error,
        revision,
        reload,
        refresh,
        openWallpaper,
        closeWallpaper,
        chooseFolder,
        mayClose,
        guard,
        copied,
        setCopied,
      }}
    >
      {children}
    </ProjectContext.Provider>
  );
}

/** Like `useState(false)`; while it is true, neither the window nor the wallpaper can be closed. */
export function useBusy(page: string): [boolean, (busy: boolean) => void] {
  const { guard } = useProject();
  const [busy, setBusy] = useState(false);
  const change = useCallback(
    (next: boolean) => {
      if (next) guard.current.busy.add(page);
      else guard.current.busy.delete(page);
      setBusy(next);
    },
    [guard, page],
  );
  return [busy, change];
}

export function useProject(): ProjectContextValue {
  const context = useContext(ProjectContext);
  if (!context) throw new Error("useProject must be used inside ProjectProvider");
  return context;
}
