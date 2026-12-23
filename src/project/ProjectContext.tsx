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
  busy: boolean;
  adding: boolean;
  editing: boolean;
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
  guard: RefObject<Guard>;
}

const ProjectContext = createContext<ProjectContextValue | null>(null);
const STORAGE_KEY = "project-folder";
const nothing = (): Guard => ({ busy: false, adding: false, editing: false });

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
  const mayLeave = async () => {
    const { busy, adding, editing } = guard.current;
    if (busy) return false; // never stop in the middle of a change
    if (!adding && !editing) return true;
    const text = t(adding ? "close.adding" : "close.editing");
    return confirm({ title: t("close.wallpaper"), text, action: t("close.leave") });
  };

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
      if (!guard.current.busy) void read();
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [read]);

  useEffect(() => {
    const unlisten = getCurrentWindow().onCloseRequested(async (event) => {
      const { busy, adding, editing } = guard.current;
      if (!busy && !adding && !editing) return;
      event.preventDefault();
      if (busy) return; // never stop in the middle of a change
      const text = t(adding ? "close.adding" : "close.editing");
      if (await confirm({ title: t("close.title"), text, action: t("close.action") })) {
        await getCurrentWindow().destroy();
      }
    });
    return () => void unlisten.then((stop) => stop());
  }, [confirm, t]);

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
        guard,
      }}
    >
      {children}
    </ProjectContext.Provider>
  );
}

export function useProject(): ProjectContextValue {
  const context = useContext(ProjectContext);
  if (!context) throw new Error("useProject must be used inside ProjectProvider");
  return context;
}
