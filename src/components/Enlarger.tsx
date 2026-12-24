import { useTranslation } from "react-i18next";
import { createDownload } from "@/components/Download";
import { backend } from "@/lib/backend";
import { useSettings } from "@/settings/SettingsContext";
import { Button } from "@/shadcn/ui/button";

/** Real-ESRGAN, which enlarges the pictures. */
export const enlarger = createDownload("enlarger", backend.enlargerInfo, backend.installEnlarger);

/** First page while Real-ESRGAN is missing, until it is downloaded or skipped. */
export function Welcome() {
  const { t } = useTranslation();
  const { updateSettings } = useSettings();
  const { progress, error } = enlarger.use();
  return (
    <div className="flex h-full flex-col items-center justify-center gap-4 overflow-y-auto p-8 text-center">
      <h1 className="text-lg font-medium">{t("welcome.title")}</h1>
      <p className="max-w-md text-sm text-muted-foreground">{t("welcome.text")}</p>
      <p className="max-w-md text-sm text-muted-foreground">{t("welcome.without")}</p>
      <enlarger.Button large />
      {error && <p className="max-w-md text-sm break-words text-destructive select-text">{error}</p>}
      {/* The download goes on after this */}
      <Button variant="ghost" onClick={() => updateSettings({ enlargerSkipped: true })}>
        {t(progress === null ? "welcome.skip" : "welcome.meanwhile")}
      </Button>
      <p className="max-w-md text-xs text-muted-foreground">{t("welcome.later")}</p>
    </div>
  );
}
