import { useState } from "react";
import { FolderOpen, ImageOff, Loader2, Plus, Settings } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Message, type MessageContent } from "@/components/Message";
import {
  backend,
  pictureUrl,
  problemText,
  SCENE_SIZES,
  sizeText,
  type SceneSize,
  type StartWith,
  type Wallpaper,
} from "@/lib/backend";
import { cssColor } from "@/lib/color";
import { LONGEST_NAME } from "@/lib/names";
import { useProject } from "@/project/ProjectContext";
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/shadcn/ui/alert-dialog";
import { Button } from "@/shadcn/ui/button";
import { Checkbox } from "@/shadcn/ui/checkbox";
import { Input } from "@/shadcn/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/shadcn/ui/select";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/shadcn/ui/sheet";

/** First page: all wallpapers of the folder. */
export function Wallpapers() {
  const { t } = useTranslation();
  const { library, wallpapers, revision, error, openWallpaper, refresh, chooseFolder } = useProject();
  const [creating, setCreating] = useState(false);
  const [settingsOf, setSettingsOf] = useState<Wallpaper | null>(null);
  const [message, setMessage] = useState<MessageContent | null>(null);

  const link = async ({ name, title }: Wallpaper) => {
    try {
      await backend.linkWallpaper(name);
      setMessage({ kind: "done", text: t("wallpapers.linked", { name: title }) });
    } catch (e) {
      setMessage({ kind: "problem", text: problemText(e, t) });
    }
    await refresh();
  };

  return (
    <div className="h-full overflow-y-auto p-6">
      <div className="mb-5 flex flex-wrap items-center gap-2">
        <p className="mr-auto min-w-0 text-xs break-all text-muted-foreground select-text">{library}</p>
        <Button variant="outline" onClick={() => void chooseFolder()}>
          <FolderOpen /> {t("project.other")}
        </Button>
        <Button onClick={() => setCreating(true)}>
          <Plus /> {t("wallpapers.new")}
        </Button>
      </div>
      {error && <p className="mb-4 text-sm text-destructive select-text">{error}</p>}
      <div className="mb-4 empty:hidden">
        <Message message={message} />
      </div>
      {wallpapers.length === 0 && (
        <p className="mx-auto max-w-md py-16 text-center text-sm text-muted-foreground">{t("wallpapers.empty")}</p>
      )}
      <ul className="grid grid-cols-[repeat(auto-fill,minmax(17rem,1fr))] gap-5">
        {wallpapers.map((w) => (
          <li key={w.name} className="flex flex-col overflow-hidden rounded-xl border bg-card">
            <div className="relative">
              <button
                type="button"
                className="block w-full text-left hover:bg-muted focus-visible:bg-muted focus-visible:outline-none"
                onClick={() => void openWallpaper(w.name)}
              >
                <span
                  className="flex aspect-video items-center justify-center"
                  style={{ background: cssColor(w.background) }}
                >
                  {w.pictures > 0 ? (
                    <img
                      src={pictureUrl(`wallpaper/${encodeURIComponent(w.name)}`, revision)}
                      alt=""
                      className="size-full"
                    />
                  ) : (
                    <ImageOff className="size-8 text-white/40" />
                  )}
                </span>
                <span className="block py-2.5 pr-12 pl-3">
                  <span className="flex items-center gap-2">
                    <span className="min-w-0 flex-1 truncate font-medium">{w.title}</span>
                    {w.size && (
                      <span className="shrink-0 rounded-md border px-1.5 py-0.5 text-xs text-muted-foreground tabular-nums">
                        {sizeText(w.size)}
                      </span>
                    )}
                  </span>
                  <span className="text-xs text-muted-foreground">{t("wallpapers.pictures", { count: w.pictures })}</span>
                </span>
              </button>
              <Button
                size="icon-sm"
                variant="ghost"
                className="absolute right-2 bottom-4 text-muted-foreground"
                title={t("wallpapers.settings")}
                aria-label={t("wallpapers.settingsOf", { name: w.title })}
                onClick={() => setSettingsOf(w)}
              >
                <Settings />
              </Button>
            </div>
            {w.linked === false && (
              <div className="mt-auto flex flex-wrap items-center gap-2 border-t px-3 py-2">
                <span className="text-xs text-muted-foreground">{t("wallpapers.notLinked")}</span>
                <Button size="sm" variant="outline" onClick={() => void link(w)}>
                  {t("wallpapers.link")}
                </Button>
              </div>
            )}
          </li>
        ))}
      </ul>
      <NewWallpaper open={creating} onOpenChange={setCreating} onProblem={setMessage} />
      {settingsOf && (
        <WallpaperSettings wallpaper={settingsOf} onClose={() => setSettingsOf(null)} onMessage={setMessage} />
      )}
    </div>
  );
}

interface SizeSelectProps {
  label: string;
  value: SceneSize;
  onChange: (size: SceneSize) => void;
  sizes?: SceneSize[];
  disabled: boolean;
}

function SizeSelect({ label, value, onChange, sizes = SCENE_SIZES, disabled }: SizeSelectProps) {
  const { t } = useTranslation();
  return (
    <div className="space-y-2">
      <h3 className="text-sm font-medium">{label}</h3>
      <Select
        value={sizeText(value)}
        disabled={disabled}
        onValueChange={(next) => onChange(sizes.find((size) => sizeText(size) === next) ?? value)}
      >
        <SelectTrigger className="w-full" aria-label={label}>
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          {sizes.map(sizeText).map((size) => (
            <SelectItem key={size} value={size}>
              {size}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      <p className="text-xs text-muted-foreground">{t("wallpapers.sizeHint")}</p>
    </div>
  );
}

interface WallpaperSettingsProps {
  wallpaper: Wallpaper;
  onClose: () => void;
  onMessage: (message: MessageContent) => void;
}

/** Settings of one wallpaper. Only there while it is open, so it always starts with what is saved. */
function WallpaperSettings({ wallpaper, onClose, onMessage }: WallpaperSettingsProps) {
  const { t } = useTranslation();
  const { refresh } = useProject();
  const { name, title, size: saved } = wallpaper;
  const [size, setSize] = useState(saved ?? SCENE_SIZES[0]);
  const [copy, setCopy] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<MessageContent | null>(null);
  const isSaved = (other: SceneSize) => saved !== null && sizeText(other) === sizeText(saved);
  const sizes = saved && !SCENE_SIZES.some(isSaved) ? [saved, ...SCENE_SIZES] : SCENE_SIZES;

  const makeCopy = async () => {
    const folder = await backend.copyWallpaper(name, size);
    try {
      await backend.linkWallpaper(folder);
      onMessage({ kind: "done", text: t("wallpapers.copied", { name: title, size: sizeText(size), folder }) });
    } catch (e) {
      onMessage({ kind: "problem", text: problemText(e, t) });
    }
  };
  const save = async () => {
    setBusy(true);
    setMessage(null);
    try {
      if (copy) {
        await makeCopy();
      } else {
        await backend.changeWallpaperSize(name, size);
        onMessage({ kind: "done", text: t("wallpapers.resized", { name: title, size: sizeText(size) }) });
      }
    } catch (e) {
      setMessage({ kind: "problem", text: problemText(e, t) });
      setBusy(false);
      return;
    }
    onClose();
    await refresh();
  };

  return (
    <AlertDialog open onOpenChange={(open) => !busy && !open && onClose()}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{t("wallpapers.settings")}</AlertDialogTitle>
          <AlertDialogDescription className="break-words">{title}</AlertDialogDescription>
        </AlertDialogHeader>
        <SizeSelect label={t("wallpapers.resize")} value={size} onChange={setSize} sizes={sizes} disabled={busy} />
        {!isSaved(size) && (
          <label className="flex items-start gap-2 text-sm">
            <Checkbox className="mt-0.5" checked={copy} disabled={busy} onCheckedChange={setCopy} />
            <span>
              {t("wallpapers.makeCopy")}
              <span className="mt-1 block text-xs text-muted-foreground">{t("wallpapers.copyText")}</span>
            </span>
          </label>
        )}
        <Message message={message} />
        <AlertDialogFooter>
          <AlertDialogCancel disabled={busy}>{t("confirm.cancel")}</AlertDialogCancel>
          <Button disabled={busy || isSaved(size)} onClick={() => void save()}>
            {busy && <Loader2 className="animate-spin" />} {t("wallpapers.save")}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

const STAGE = "stage";
const EMPTY = "empty";
const COPY = "copy:";

function startWith(choice: string): StartWith {
  if (choice.startsWith(COPY)) return { copy: choice.slice(COPY.length) };
  return choice === STAGE ? "characterStage" : "empty";
}

interface NewWallpaperProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Something went wrong after the wallpaper was made. */
  onProblem: (message: MessageContent) => void;
}

function NewWallpaper({ open, onOpenChange, onProblem }: NewWallpaperProps) {
  const { t } = useTranslation();
  const { wallpapers, openWallpaper, refresh } = useProject();
  const [title, setTitle] = useState("");
  const [chosen, setChoice] = useState(STAGE);
  const [size, setSize] = useState(SCENE_SIZES[0]);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<MessageContent | null>(null);
  // Another folder was chosen meanwhile
  const gone = chosen.startsWith(COPY) && !wallpapers.some((w) => COPY + w.name === chosen);
  const choice = gone ? STAGE : chosen;
  const start = (value: string | null) => {
    const source = wallpapers.find((w) => COPY + w.name === value);
    if (source) return t("wallpapers.copyOf", { name: source.title });
    return t(value === STAGE ? "wallpapers.fromStage" : "wallpapers.fromNothing");
  };

  const hint = choice === STAGE ? "fromStageHint" : choice === EMPTY ? "fromNothingHint" : "copyHint";

  const create = async () => {
    setBusy(true);
    setMessage(null);
    try {
      const name = await backend.createWallpaper(title, startWith(choice), size);
      setTitle("");
      onOpenChange(false);
      try {
        await backend.linkWallpaper(name);
        await openWallpaper(name);
      } catch (e) {
        onProblem({ kind: "problem", text: problemText(e, t) });
        await refresh();
      }
    } catch (e) {
      setMessage({ kind: "problem", text: problemText(e, t) });
    }
    setBusy(false);
  };

  return (
    <Sheet open={open} onOpenChange={(next) => !busy && onOpenChange(next)}>
      <SheetContent side="right">
        <SheetHeader>
          <SheetTitle>{t("wallpapers.new")}</SheetTitle>
          <SheetDescription>{t("wallpapers.newText")}</SheetDescription>
        </SheetHeader>
        <form
          className="space-y-5 overflow-y-auto p-4"
          onSubmit={(e) => {
            e.preventDefault();
            if (!busy && title.trim()) void create();
          }}
        >
          <label className="block text-sm font-medium">
            {t("wallpapers.name")}
            <Input
              className="mt-2 font-normal"
              value={title}
              maxLength={LONGEST_NAME}
              disabled={busy}
              onChange={(e) => setTitle(e.target.value)}
            />
          </label>
          <div className="space-y-2">
            <h3 className="text-sm font-medium">{t("wallpapers.start")}</h3>
            <Select value={choice} disabled={busy} onValueChange={(next) => setChoice(next ?? STAGE)}>
              <SelectTrigger className="w-full" aria-label={t("wallpapers.start")}>
                <SelectValue className="truncate">{start}</SelectValue>
              </SelectTrigger>
              <SelectContent>
                {[STAGE, EMPTY, ...wallpapers.map((w) => COPY + w.name)].map((value) => (
                  <SelectItem key={value} value={value}>
                    {start(value)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <p className="text-xs text-muted-foreground">{t(`wallpapers.${hint}`)}</p>
          </div>
          <SizeSelect label={t("wallpapers.size")} value={size} onChange={setSize} disabled={busy} />
          <Message message={message} />
          <Button type="submit" size="lg" className="w-full" disabled={busy || !title.trim()}>
            {busy && <Loader2 className="animate-spin" />} {t("wallpapers.create")}
          </Button>
        </form>
      </SheetContent>
    </Sheet>
  );
}
