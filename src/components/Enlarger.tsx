import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from "react";
import { Popover } from "@base-ui/react/popover";
import { Download, Info, Loader2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { backend, problemText, type EnlargerInfo } from "@/lib/backend";
import { useSettings } from "@/settings/SettingsContext";
import { Button } from "@/shadcn/ui/button";

interface Enlarger {
  info: EnlargerInfo | null;
  loading: boolean;
  /** 0..1 while it is downloaded, else null. */
  progress: number | null;
  error: string | null;
  install: () => Promise<void>;
}

const EnlargerContext = createContext<Enlarger | null>(null);

/** Real-ESRGAN: whether it is there, and its download, which goes on when the page changes. */
export function EnlargerProvider({ children }: { children: ReactNode }) {
  const { t } = useTranslation();
  const [info, setInfo] = useState<EnlargerInfo | null>(null);
  const [loading, setLoading] = useState(true);
  const [progress, setProgress] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);

  const read = useCallback(() => backend.enlargerInfo().then(setInfo, () => {}).finally(() => setLoading(false)), []);
  useEffect(() => void read(), [read]);

  const install = async () => {
    if (progress !== null) return;
    setError(null);
    setProgress(0);
    try {
      await backend.installEnlarger(setProgress);
    } catch (e) {
      setError(problemText(e, t));
    }
    await read();
    setProgress(null);
  };

  return <EnlargerContext.Provider value={{ info, loading, progress, error, install }}>{children}</EnlargerContext.Provider>;
}

export function useEnlarger(): Enlarger {
  const context = useContext(EnlargerContext);
  if (!context) throw new Error("useEnlarger must be used inside EnlargerProvider");
  return context;
}

/** The download button, and next to it what exactly it does. */
function DownloadEnlarger({ large = false }: { large?: boolean }) {
  const { t } = useTranslation();
  const { info, progress, install } = useEnlarger();
  if (!info) return null;
  const size = { size: Math.round(info.size / 1e6) };
  return (
    <div className="flex shrink-0 items-center gap-1">
      <Button size={large ? "lg" : "sm"} disabled={progress !== null} onClick={() => void install()}>
        {progress === null ? <Download /> : <Loader2 className="animate-spin" />}
        {progress === null
          ? t("enlarger.download", size)
          : progress < 1
            ? t("enlarger.downloading", { percent: Math.floor(progress * 100) })
            : t("enlarger.unpacking")}
      </Button>
      <Popover.Root>
        <Popover.Trigger
          openOnHover
          delay={100}
          render={<Button variant="ghost" size="icon-sm" aria-label={t("enlarger.about")} />}
        >
          <Info />
        </Popover.Trigger>
        <Popover.Portal>
          <Popover.Positioner side="bottom" align="end" sideOffset={6} collisionPadding={12} className="z-[60]">
            <Popover.Popup className="w-96 max-w-[calc(100vw-1.5rem)] space-y-2 rounded-lg border bg-popover p-4 text-sm text-popover-foreground shadow-md outline-none select-text">
              <Popover.Title className="font-medium">{t("enlarger.about")}</Popover.Title>
              <p>{t("enlarger.why")}</p>
              <dl className="space-y-2">
                <div>
                  <dt className="text-xs text-muted-foreground">{t("enlarger.from")}</dt>
                  <dd className="text-xs break-all">{info.page}</dd>
                </div>
                <div>
                  <dt className="text-xs text-muted-foreground">{t("enlarger.to")}</dt>
                  <dd className="text-xs break-all">{info.folder}</dd>
                </div>
              </dl>
              <p className="text-xs text-muted-foreground">{t("enlarger.details", size)}</p>
            </Popover.Popup>
          </Popover.Positioner>
        </Popover.Portal>
      </Popover.Root>
    </div>
  );
}

/** First page while Real-ESRGAN is missing, until it is downloaded or skipped. */
export function Welcome() {
  const { t } = useTranslation();
  const { updateSettings } = useSettings();
  const { progress, error } = useEnlarger();
  return (
    <div className="flex h-full flex-col items-center justify-center gap-4 overflow-y-auto p-8 text-center">
      <h1 className="text-lg font-medium">{t("welcome.title")}</h1>
      <p className="max-w-md text-sm text-muted-foreground">{t("welcome.text")}</p>
      <p className="max-w-md text-sm text-muted-foreground">{t("welcome.without")}</p>
      <DownloadEnlarger large />
      {error && <p className="max-w-md text-sm break-words text-destructive select-text">{error}</p>}
      {/* The download goes on after this */}
      <Button variant="ghost" onClick={() => updateSettings({ enlargerSkipped: true })}>
        {t(progress === null ? "welcome.skip" : "welcome.meanwhile")}
      </Button>
      <p className="max-w-md text-xs text-muted-foreground">{t("welcome.later")}</p>
    </div>
  );
}

/** The download where it is needed, after it was skipped. */
export function EnlargerHint() {
  const { t } = useTranslation();
  const { info, error } = useEnlarger();
  if (!info || info.ready) return null;
  return (
    <div className="space-y-2 rounded-lg border px-3 py-2 text-sm">
      <p>{t("enlarger.hint")}</p>
      <DownloadEnlarger />
      {error && <p className="text-xs break-words text-destructive select-text">{error}</p>}
    </div>
  );
}

export function EnlargerSettings() {
  const { t } = useTranslation();
  const { info, error } = useEnlarger();
  if (!info) return null;
  return (
    <section className="space-y-2">
      <h3 className="text-sm font-medium">{t("enlarger.title")}</h3>
      <p className="text-xs text-muted-foreground">{t(info.ready ? "enlarger.installed" : "enlarger.missing")}</p>
      {info.ready ? (
        <p className="text-xs break-all text-muted-foreground select-text">{info.folder}</p>
      ) : (
        <DownloadEnlarger />
      )}
      {error && <p className="text-xs text-destructive select-text">{error}</p>}
    </section>
  );
}
