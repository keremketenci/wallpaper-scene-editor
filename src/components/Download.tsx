import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from "react";
import { Popover } from "@base-ui/react/popover";
import { Download as DownloadIcon, Info, Loader2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { problemText, type DownloadInfo } from "@/lib/backend";
import { Button as PlainButton } from "@/shadcn/ui/button";

interface Download {
  info: DownloadInfo | null;
  loading: boolean;
  /** 0..1 while it is downloaded, else null. */
  progress: number | null;
  error: string | null;
  install: () => Promise<void>;
}

/** Something this program can do more with, which the user downloads with a button. `name` is where its texts are. */
export function createDownload(
  name: "enlarger" | "finder",
  read: () => Promise<DownloadInfo>,
  run: (onProgress: (part: number) => void) => Promise<void>,
) {
  const Context = createContext<Download | null>(null);

  /** Whether it is there, and its download, which goes on when the page changes. */
  function Provider({ children }: { children: ReactNode }) {
    const { t } = useTranslation();
    const [info, setInfo] = useState<DownloadInfo | null>(null);
    const [loading, setLoading] = useState(true);
    const [progress, setProgress] = useState<number | null>(null);
    const [error, setError] = useState<string | null>(null);

    const refresh = useCallback(() => read().then(setInfo, () => {}).finally(() => setLoading(false)), []);
    useEffect(() => void refresh(), [refresh]);

    const install = async () => {
      if (progress !== null) return;
      setError(null);
      setProgress(0);
      try {
        await run(setProgress);
      } catch (e) {
        setError(problemText(e, t));
      }
      await refresh();
      setProgress(null);
    };

    return <Context.Provider value={{ info, loading, progress, error, install }}>{children}</Context.Provider>;
  }

  function use(): Download {
    const context = useContext(Context);
    if (!context) throw new Error(`${name} must be used inside its provider`);
    return context;
  }

  /** The download button, and next to it what exactly it does. */
  function Button({ large = false }: { large?: boolean }) {
    const { t } = useTranslation();
    const { info, progress, install } = use();
    if (!info) return null;
    const size = { size: Math.round(info.size / 1e6) };
    return (
      <div className="flex shrink-0 items-center gap-1">
        <PlainButton size={large ? "lg" : "sm"} disabled={progress !== null} onClick={() => void install()}>
          {progress === null ? <DownloadIcon /> : <Loader2 className="animate-spin" />}
          {progress === null
            ? t("download.start", size)
            : progress < 1
              ? t("download.running", { percent: Math.floor(progress * 100) })
              : t("download.unpacking")}
        </PlainButton>
        <Popover.Root>
          <Popover.Trigger
            openOnHover
            delay={100}
            render={<PlainButton variant="ghost" size="icon-sm" aria-label={t("download.about")} />}
          >
            <Info />
          </Popover.Trigger>
          <Popover.Portal>
            <Popover.Positioner side="bottom" align="end" sideOffset={6} collisionPadding={12} className="z-[60]">
              <Popover.Popup className="w-96 max-w-[calc(100vw-1.5rem)] space-y-2 rounded-lg border bg-popover p-4 text-sm text-popover-foreground shadow-md outline-none select-text">
                <Popover.Title className="font-medium">{t("download.about")}</Popover.Title>
                <p>{t(`${name}.why`)}</p>
                <dl className="space-y-2">
                  <div>
                    <dt className="text-xs text-muted-foreground">{t("download.from")}</dt>
                    {info.pages.map((page) => (
                      <dd key={page} className="text-xs break-all">
                        {page}
                      </dd>
                    ))}
                  </div>
                  <div>
                    <dt className="text-xs text-muted-foreground">{t("download.to")}</dt>
                    <dd className="text-xs break-all">{info.folder}</dd>
                  </div>
                </dl>
                <p className="text-xs text-muted-foreground">{t(`${name}.details`, size)}</p>
              </Popover.Popup>
            </Popover.Positioner>
          </Popover.Portal>
        </Popover.Root>
      </div>
    );
  }

  /** The download where it is needed. */
  function Hint() {
    const { t } = useTranslation();
    const { info, error } = use();
    if (!info || info.ready) return null;
    return (
      <div className="space-y-2 rounded-lg border px-3 py-2 text-sm">
        <p>{t(`${name}.hint`)}</p>
        <Button />
        {error && <p className="text-xs break-words text-destructive select-text">{error}</p>}
      </div>
    );
  }

  /** Its part of the settings. */
  function Section() {
    const { t } = useTranslation();
    const { info, error } = use();
    if (!info) return null;
    return (
      <section className="space-y-2">
        <h3 className="text-sm font-medium">{t(`${name}.title`)}</h3>
        <p className="text-xs text-muted-foreground">{t(info.ready ? `${name}.installed` : `${name}.missing`)}</p>
        {info.ready ? (
          <p className="text-xs break-all text-muted-foreground select-text">{info.folder}</p>
        ) : (
          <Button />
        )}
        {error && <p className="text-xs text-destructive select-text">{error}</p>}
      </section>
    );
  }

  return { Provider, use, Button, Hint, Section };
}
