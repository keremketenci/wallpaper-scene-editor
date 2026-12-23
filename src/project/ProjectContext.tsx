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
import { backend, problemText, type Overview } from "@/lib/backend";

/** What would be lost by closing the window. */
interface Guard {
  busy: boolean;
  adding: boolean;
  editing: boolean;
}

interface ProjectContextValue {
  /** null while loading or without a project. */
  overview: Overview | null;
  loading: boolean;
  error: string | null;
  /** Counts up when pictures of versions may have changed. */
  revision: number;
  reload: () => Promise<Overview | null>;
  chooseFolder: () => Promise<void>;
  guard: RefObject<Guard>;
}

const ProjectContext = createContext<ProjectContextValue | null>(null);
const STORAGE_KEY = "project-folder";

export function ProjectProvider({ children }: { children: ReactNode }) {
  const { t } = useTranslation();
  const confirm = useConfirm();
  const [overview, setOverview] = useState<Overview | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);
  const guard = useRef<Guard>({ busy: false, adding: false, editing: false });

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

  const start = useCallback(
    async (folder: string | null, chosen: boolean) => {
      try {
        const root = await backend.openProject(folder, chosen);
        if (root) {
          localStorage.setItem(STORAGE_KEY, root);
          await reload();
        }
      } catch (e) {
        setError(problemText(e, t));
      }
      setLoading(false);
    },
    [reload, t],
  );

  const started = useRef(false);
  useEffect(() => {
    if (started.current) return;
    started.current = true;
    void start(localStorage.getItem(STORAGE_KEY), false);
  }, [start]);

  const chooseFolder = async () => {
    if (guard.current.busy) return;
    const folder = await open({
      directory: true,
      title: t("project.choose"),
      defaultPath: overview?.root,
    });
    if (folder) await start(folder, true);
  };

  // Pictures are put into the inbox while the window is in the background
  const hasProject = overview !== null;
  useEffect(() => {
    if (!hasProject) return;
    const onFocus = () => {
      if (!guard.current.busy) void reload();
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [hasProject, reload]);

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
      value={{ overview, loading, error, revision, reload, chooseFolder, guard }}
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
