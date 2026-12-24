import { useState } from "react";
import { Undo2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Info } from "@/components/Info";
import { backend, pictureUrl, problemText, type Removed } from "@/lib/backend";
import { Button } from "@/shadcn/ui/button";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/shadcn/ui/sheet";

interface BringBackProps {
  disabled: boolean;
  /** Asked before the list opens, false if there is unfinished work to keep. */
  onOpen: () => Promise<boolean>;
  onPick: (item: Removed) => void;
}

/** Removed characters and pictures from before an edit, to bring them back. */
export function BringBack({ disabled, onOpen, onPick }: BringBackProps) {
  const { t, i18n } = useTranslation();
  const [open, setOpen] = useState(false);
  const [found, setFound] = useState<Removed[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const show = async () => {
    if (!(await onOpen())) return;
    setError(null);
    setFound(null);
    setOpen(true);
    try {
      setFound(await backend.removed());
    } catch (e) {
      setError(problemText(e, t));
    }
  };

  const time = new Intl.DateTimeFormat(i18n.language, { dateStyle: "medium", timeStyle: "short" });
  const groups = [
    { title: t("bringBack.removed"), hint: null, items: found?.filter((r) => !r.edit) ?? [] },
    { title: t("bringBack.edits"), hint: t("bringBack.editsHint"), items: found?.filter((r) => r.edit) ?? [] },
  ];
  return (
    <>
      <Button variant="outline" disabled={disabled} onClick={() => void show()}>
        <Undo2 /> {t("bringBack.open")}
      </Button>
      <Sheet open={open} onOpenChange={setOpen}>
        <SheetContent className="gap-0">
          <SheetHeader className="pr-12">
            <SheetTitle>{t("bringBack.title")}</SheetTitle>
            <SheetDescription>{t("bringBack.text")}</SheetDescription>
          </SheetHeader>
          <div className="min-h-0 flex-1 space-y-5 overflow-y-auto px-4 pb-4">
            {error && <p className="text-destructive select-text">{error}</p>}
            {found?.length === 0 && <p className="text-muted-foreground">{t("bringBack.none")}</p>}
            {groups
              .filter((group) => group.items.length > 0)
              .map(({ title, hint, items }) => (
                <section key={title} className="space-y-2">
                  <h3 className="flex items-center gap-1 font-medium">
                    {title}
                    {hint && <Info text={hint} />}
                  </h3>
                  <ul className="space-y-1">
                    {items.map((item) => (
                      <li key={item.name} className="flex items-center gap-3 rounded-md border p-2">
                        <span className="flex size-14 shrink-0 items-center justify-center overflow-hidden rounded bg-neutral-800">
                          <img
                            src={pictureUrl(`removed/${encodeURIComponent(item.name)}`)}
                            alt=""
                            loading="lazy"
                            className="max-h-full max-w-full"
                          />
                        </span>
                        <span className="min-w-0 flex-1">
                          <span className="line-clamp-2 break-words">{item.label}</span>
                          <span className="block text-xs text-muted-foreground">{time.format(item.time)}</span>
                        </span>
                        <Button
                          variant="outline"
                          size="sm"
                          aria-label={t("bringBack.item", { name: item.label })}
                          onClick={() => {
                            setOpen(false);
                            onPick(item);
                          }}
                        >
                          {t("bringBack.action")}
                        </Button>
                      </li>
                    ))}
                  </ul>
                </section>
              ))}
          </div>
        </SheetContent>
      </Sheet>
    </>
  );
}
