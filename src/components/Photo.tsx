import { useCallback, useEffect, useRef, useState } from "react";
import { FolderOpen, ImageDown } from "lucide-react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useTranslation } from "react-i18next";
import { Message, type MessageContent } from "@/components/Message";
import { ScreenPreview } from "@/components/ScreenPreview";
import { VersionList } from "@/components/VersionList";
import {
  backend,
  loadImage,
  pictureUrl,
  problemText,
  type Color,
  type Details,
  type Item,
  type Place,
} from "@/lib/backend";
import { cssColor, hexColor, parseHex, SCREEN_H, SCREEN_W } from "@/lib/screen";
import { useProject } from "@/project/ProjectContext";
import { Button } from "@/shadcn/ui/button";
import { Input } from "@/shadcn/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/shadcn/ui/select";

interface Selected {
  item: Item;
  details: Details;
  image: HTMLImageElement;
}

const WIDTHS = [1920, 2560, 3840];
const sizeText = (width: number) => `${width} × ${(width * SCREEN_H) / SCREEN_W}`;

/** The smallest size that fills this screen without being enlarged. */
function screenWidth(): number {
  const { width, height } = window.screen;
  const needed = Math.max(width, (height * SCREEN_W) / SCREEN_H) * window.devicePixelRatio;
  return WIDTHS.find((w) => w >= needed - 2) ?? WIDTHS[WIDTHS.length - 1];
}

/**
 * Makes a still picture of the wallpaper for the Windows desktop. Never changes the wallpaper.
 * `saves` counts up when a picture was changed.
 */
export function Photo({ saves }: { saves: number }) {
  const { t } = useTranslation();
  const { overview, revision } = useProject();
  const [selected, setSelected] = useState<Selected | null>(null);
  const [place, setPlace] = useState<Place | null>(null);
  /** null: the color of the wallpaper. */
  const [color, setColor] = useState<Color | null>(null);
  /** What is typed in the color field, until it is a color. */
  const [typed, setTyped] = useState<string | null>(null);
  const [ownWidth] = useState(screenWidth);
  const [width, setWidth] = useState(ownWidth);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<MessageContent | null>(null);
  const [saved, setSaved] = useState<string | null>(null);

  const versions = overview?.versions ?? [];
  const shown = color ?? overview?.background ?? [21, 33, 31];
  const old = selected?.details.place;
  const moved = !!place && !!old && (place.x !== old.x || place.y !== old.y || place.scale !== old.scale);

  const fail = useCallback((e: unknown) => setMessage({ kind: "problem", text: problemText(e, t) }), [t]);

  const wanted = useRef("");
  const pictures = useRef(0);
  const show = async (item: Item, keepPlace: boolean) => {
    wanted.current = item.key;
    try {
      const [details, image] = await Promise.all([
        backend.versionDetails(item.key),
        loadImage(pictureUrl(`version/${item.key}`, ++pictures.current)),
      ]);
      if (wanted.current !== item.key) return; // another one was clicked meanwhile
      setSelected({ item, details, image });
      if (!keepPlace) setPlace(details.place);
    } catch (e) {
      if (wanted.current === item.key) fail(e);
    }
  };

  // The pictures and places may have changed on the other pages
  useEffect(() => {
    const same = versions.find((v) => v.key === wanted.current);
    const item = same ?? versions[0];
    if (item) void show(item, !!same && moved);
    else setSelected(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [revision]);

  const pick = (item: Item) => {
    setMessage(null);
    setSaved(null);
    void show(item, false);
  };

  const pickColor = (next: Color | null) => {
    setColor(next);
    setTyped(null);
  };

  const save = async () => {
    if (!selected || !place) return;
    setBusy(true);
    setSaved(null);
    setMessage({ kind: "busy", text: t("photo.saving") });
    try {
      const path = await backend.savePhoto(selected.item.key, place, shown, width);
      setSaved(path);
      setMessage({ kind: "done", text: t("photo.saved", { name: path.split(/[\\/]/).pop() }) });
    } catch (e) {
      fail(e);
    }
    setBusy(false);
  };

  const label = (w: number) => (w === ownWidth ? t("photo.thisScreen", { size: sizeText(w) }) : sizeText(w));
  return (
    <div className="flex h-full">
      <VersionList
        label={t("tabs.photo")}
        versions={versions}
        current={selected?.item.key}
        disabled={busy}
        revision={saves}
        onPick={pick}
      />
      <section className="relative min-w-0 flex-1 bg-neutral-800">
        {versions.length === 0 && (
          <p className="absolute inset-x-0 top-1/3 z-10 text-center text-sm text-neutral-300">{t("characters.none")}</p>
        )}
        <ScreenPreview
          plain
          image={selected?.image ?? null}
          width={selected?.details.width ?? 0}
          height={selected?.details.height ?? 0}
          center={selected?.details.center ?? 0}
          place={place}
          background={cssColor(shown)}
          onPlace={(p) => !busy && setPlace(p)}
        />
      </section>
      <aside className="flex w-80 shrink-0 flex-col gap-5 overflow-y-auto border-l p-4">
        <p className="text-sm text-muted-foreground">{t("photo.hint")}</p>
        <section className="space-y-2">
          <h2 className="text-sm font-medium">{t("photo.color")}</h2>
          <div className="flex gap-2">
            <input
              type="color"
              aria-label={t("photo.color")}
              className="h-8 w-12 shrink-0 cursor-pointer rounded-lg border bg-transparent p-0.5"
              value={hexColor(shown)}
              disabled={busy}
              onChange={(e) => pickColor(parseHex(e.target.value))}
            />
            <Input
              aria-label={`${t("photo.color")}, #RRGGBB`}
              className="font-mono"
              spellCheck={false}
              value={typed ?? hexColor(shown)}
              disabled={busy}
              onChange={(e) => {
                setTyped(e.target.value);
                const next = parseHex(e.target.value);
                if (next) setColor(next);
              }}
              onBlur={() => setTyped(null)}
            />
          </div>
          <Button variant="outline" size="sm" disabled={busy || !color} onClick={() => pickColor(null)}>
            {t("photo.wallpaperColor")}
          </Button>
        </section>
        <section className="space-y-2">
          <h2 className="text-sm font-medium">{t("photo.position")}</h2>
          <p className="text-xs text-muted-foreground">{t("photo.positionHint")}</p>
          <Button variant="outline" size="sm" disabled={busy || !moved} onClick={() => old && setPlace(old)}>
            {t("photo.reset")}
          </Button>
        </section>
        <section className="space-y-2">
          <h2 className="text-sm font-medium">{t("photo.size")}</h2>
          <Select value={width} disabled={busy} onValueChange={(w) => w && setWidth(w)}>
            <SelectTrigger className="w-full" aria-label={t("photo.size")}>
              <SelectValue>{(w: number) => label(w)}</SelectValue>
            </SelectTrigger>
            <SelectContent>
              {WIDTHS.map((w) => (
                <SelectItem key={w} value={w}>
                  {label(w)}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </section>
        <Button size="lg" disabled={busy || !selected || !place} onClick={() => void save()}>
          <ImageDown /> {t("photo.save")}
        </Button>
        <Message message={message} />
        {saved && (
          <Button variant="outline" onClick={() => revealItemInDir(saved).catch(fail)}>
            <FolderOpen /> {t("photo.folder")}
          </Button>
        )}
      </aside>
    </div>
  );
}
