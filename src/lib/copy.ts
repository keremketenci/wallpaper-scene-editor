import { useTranslation } from "react-i18next";
import type { MessageContent } from "@/components/Message";
import { backend, type CopiedPart, type Version } from "@/lib/backend";
import { useProject } from "@/project/ProjectContext";

/** Copying something to other versions, and taking the last copy back. */
export function useCopy(page: "characters" | "motion", setMessage: (message: MessageContent) => void) {
  const { t } = useTranslation();
  const { overview, reload, copied, setCopied } = useProject();
  const labels = (keys: string[]) =>
    keys.map((key) => overview?.versions.find((v: Version) => v.key === key)?.label ?? key).join("\n");

  /** `name`: what is copied, for the message. */
  const copy = async (key: string, what: CopiedPart, name: string, to: string[]) => {
    const progress = (part: number) =>
      setMessage({ kind: "busy", text: t("copy.busy", { name, percent: Math.floor(part * 100) }) });
    progress(0);
    setCopied(null);
    const missing = await backend.copyToVersions(key, what, to, progress);
    const done = to.filter((k) => !missing.includes(k));
    if (done.length) setCopied(page);
    await reload();
    const texts = [
      done.length && `${t("copy.done", { name })}\n${labels(done)}`,
      missing.length && `${t(what === "cigarette" ? "copy.drawnWith" : "copy.missing")}\n${labels(missing)}`,
      done.length && t("copy.look"),
    ];
    setMessage({ kind: done.length ? "done" : "info", text: texts.filter(Boolean).join("\n\n") });
  };
  const takeBack = async () => {
    await backend.takeBackCopy();
    setCopied(null);
    await reload();
    setMessage({ kind: "done", text: t("copy.takenBack") });
  };
  /** The last copy was made on this page and can be taken back. */
  return { copy, takeBack, canTakeBack: copied === page };
}
