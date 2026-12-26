import { useCallback, useEffect, useRef, useState } from "react";
import { FolderOpen, ImageDown } from "lucide-react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useTranslation } from "react-i18next";
import { ColorField } from "@/components/ColorField";
import { useConfirm } from "@/components/Confirm";
import { Info } from "@/components/Info";
import { Message, type MessageContent } from "@/components/Message";
import { PlaceButtons } from "@/components/PlaceButtons";
import { SavedPhotos } from "@/components/SavedPhotos";
import { ScreenPreview } from "@/components/ScreenPreview";
import { UndoButton } from "@/components/UndoButton";
import { VersionList } from "@/components/VersionList";
import {
  backend,
  loadImage,
  nextRevision,
  pictureUrl,
  problemText,
  type Color,
  type Details,
  type Place,
  type SavedPhoto,
  type Shot,
  type Version,
} from "@/lib/backend";
import { cssColor } from "@/lib/color";
import { useHistory, useUndoKey } from "@/lib/history";
import { SCREEN_H, SCREEN_W } from "@/lib/screen";
import { useBusy, useProject } from "@/project/ProjectContext";
import { Button } from "@/shadcn/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/shadcn/ui/select";

interface Selected {
  item: Version;
  details: Details;
  image: HTMLImageElement;
}

/** A saved photo that is being changed, as it is in its file. */
interface OpenPhoto {
  name: string;
  shot: Shot;
  width: number;
}

const WIDTHS = [1920, 2560, 3840];
const sizeText = (width: number) => `${width} × ${(width * SCREEN_H) / SCREEN_W}`;

const samePlace = (a: Place, b: Place) => a.x === b.x && a.y === b.y && a.scale === b.scale;

/** The smallest size that fills this screen without being enlarged. */
function screenWidth(): number {
  const { width, height } = window.screen;
  const needed = Math.max(width, (height * SCREEN_W) / SCREEN_H) * window.devicePixelRatio;
  return WIDTHS.find((w) => w >= needed - 2) ?? WIDTHS[WIDTHS.length - 1];
}

interface PhotoProps {
  /** What was added or picked last on the other pages. This page shows it too when it is opened. */
  selectedKey: string | null;
  /** Counts up when a picture was changed. */
  saves: number;
  active: boolean;
}

/**
 * Makes a still picture of the wallpaper for the Windows desktop, and changes saved ones. Never
 * changes the wallpaper.
 */
export function Photo({ selectedKey, saves, active }: PhotoProps) {
  const { t } = useTranslation();
  const confirm = useConfirm();
  const { overview, revision } = useProject();
  const [selected, setSelected] = useState<Selected | null>(null);
  const [place, setPlace] = useState<Place | null>(null);
  /** null: the color of the wallpaper. */
  const [color, setColor] = useState<Color | null>(null);
  const [ownWidth] = useState(screenWidth);
  const [width, setWidth] = useState(ownWidth);
  const [busy, setBusy] = useBusy("photo");
  const [message, setMessage] = useState<MessageContent | null>(null);
  /** The photo that was saved or opened last. */
  const [file, setFile] = useState<string | null>(null);
  const [photos, setPhotos] = useState<SavedPhoto[]>([]);
  const [photo, setPhoto] = useState<OpenPhoto | null>(null);

  const page = useRef<HTMLDivElement>(null);
  const history = useHistory({ place, color, width }, (old) => {
    setPlace(old.place);
    setColor(old.color);
    setWidth(old.width);
  });
  const undo = () => {
    if (busy) return;
    setMessage(null);
    history.undo();
  };
  useUndoKey(page, undo);

  const versions = overview?.versions ?? [];
  const shown = color ?? overview?.background ?? [21, 33, 31];
  const old = photo?.shot.place ?? selected?.details.place;
  const moved = !!place && !!old && !samePlace(place, old);
  const changed = photo !== null && (moved || cssColor(shown) !== cssColor(photo.shot.color) || width !== photo.width);

  const fail = useCallback((e: unknown) => setMessage({ kind: "problem", text: problemText(e, t) }), [t]);

  const wanted = useRef("");
  /** Without a place: the one in the wallpaper. Returns whether it is shown now. */
  const show = async (item: Version, at: Place | null) => {
    wanted.current = item.key;
    try {
      const [details, image] = await Promise.all([
        backend.versionDetails(item.key),
        loadImage(pictureUrl(`worn/${item.key}`, nextRevision())),
      ]);
      if (wanted.current !== item.key) return false; // another one was clicked meanwhile
      history.opened(at !== null);
      setSelected({ item, details, image });
      setPlace(at ?? details.place);
      return true;
    } catch (e) {
      if (wanted.current === item.key) fail(e);
      return false;
    }
  };

  const lists = useRef(0);
  const listPhotos = useCallback(async () => {
    const n = ++lists.current;
    try {
      const found = await backend.photos();
      if (n !== lists.current) return;
      setPhotos(found);
      // Deleted in the folder: what is on the screen can still be saved as a new one
      setPhoto((open) => (open && found.some((p) => p.name === open.name) ? open : null));
    } catch (e) {
      fail(e);
    }
  }, [fail]);

  // The pictures and places may have changed on the other pages
  useEffect(() => {
    // It may have another name since then, or its old name may belong to another one
    const mine = selected?.item.key === wanted.current ? selected.item : null;
    const same = versions.find((v) => (mine ? v.id === mine.id : v.key === wanted.current));
    const item = same ?? versions[0];
    if (item) void show(item, same && (moved || photo) ? place : null);
    else setSelected(null);
    if (!same) setPhoto(null);
    void listPhotos();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [revision]);

  // Not while something here is unfinished
  const followed = useRef<string | null>(null);
  useEffect(() => {
    if (!active || selectedKey === followed.current) return;
    const next = versions.find((v) => v.key === selectedKey);
    if (!next) return;
    followed.current = selectedKey;
    if (moved || photo || busy || next.key === wanted.current) return;
    setMessage(null);
    setFile(null);
    void show(next, null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [revision, active, selectedKey]);

  const mayLeave = async () =>
    !changed ||
    confirm({ title: t("characters.discardTitle"), text: t("photo.discardText"), action: t("characters.discard") });

  // Color and size for new photos, while a saved one is open
  const forNew = useRef({ color, width });
  const pick = async (item: Version) => {
    if (!(await mayLeave())) return;
    setMessage(null);
    setFile(null);
    if (photo) {
      history.opened(false);
      setPhoto(null);
      setColor(forNew.current.color);
      setWidth(forNew.current.width);
    }
    void show(item, null);
  };

  const openPhoto = async ({ name, key }: SavedPhoto) => {
    const item = versions.find((v) => v.key === key);
    if (!item || name === photo?.name || !(await mayLeave())) return;
    setBusy(true);
    setMessage(null);
    try {
      const { width: photoWidth, ...shot } = await backend.photo(name);
      if (await show(item, shot.place)) {
        if (!photo) forNew.current = { color, width };
        history.opened(false);
        setPhoto({ name, shot, width: photoWidth });
        setColor(shot.color);
        setWidth(photoWidth);
        setFile(`${overview?.root}\\photos\\${name}`);
      }
    } catch (e) {
      fail(e);
    }
    setBusy(false);
  };

  /** Afterwards a changed photo stays open. A new one does not, so the next one never replaces it. */
  const save = async (replace: string | null) => {
    if (!selected || !place) return;
    setBusy(true);
    setFile(null);
    setMessage({ kind: "busy", text: t("photo.saving") });
    try {
      const shot = { key: selected.item.key, place, color: shown };
      const path = await backend.savePhoto(shot, width, replace);
      const name = path.split(/[\\/]/).pop() ?? "";
      setFile(path);
      setPhoto(replace ? { name, shot, width } : null);
      setMessage({ kind: "done", text: t(replace ? "photo.changed" : "photo.saved", { name }) });
      await listPhotos();
    } catch (e) {
      fail(e);
    }
    setBusy(false);
  };

  const label = (w: number) => (w === ownWidth ? t("photo.thisScreen", { size: sizeText(w) }) : sizeText(w));
  return (
    <div ref={page} className="flex h-full">
      <VersionList
        label={t("tabs.photo")}
        versions={versions}
        current={selected?.item.key}
        disabled={busy}
        revision={saves}
        onPick={(item) => void pick(item)}
      />
      <section className="flex min-w-0 flex-1 flex-col">
        <div className="relative min-h-0 flex-1 bg-neutral-800">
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
            items={selected?.details.items}
            background={cssColor(shown)}
            onPlace={(p) => !busy && setPlace(p)}
          />
        </div>
        <SavedPhotos photos={photos} current={photo?.name} disabled={busy} onOpen={(p) => void openPhoto(p)} />
      </section>
      <aside className="flex w-80 shrink-0 flex-col border-l">
        <div className="min-h-0 flex-1 space-y-5 overflow-y-auto p-4">
          <h2 className="flex items-center gap-1 text-sm font-medium">
            {t("tabs.photo")}
            <Info text={t("photo.hint")} />
          </h2>
          {photo && <p className="text-sm text-muted-foreground">{t("photo.openHint")}</p>}
          <section className="space-y-2">
            <h2 className="text-sm font-medium">{t("photo.color")}</h2>
            <ColorField color={shown} disabled={busy} onColor={setColor} />
            <Button variant="outline" size="sm" disabled={busy || !color} onClick={() => setColor(null)}>
              {t("photo.wallpaperColor")}
            </Button>
          </section>
          <section className="space-y-2">
            <h2 className="flex items-center gap-1 text-sm font-medium">
              {t("photo.position")}
              <Info text={`${t("place.hint")} ${t("photo.positionHint")}`} />
            </h2>
            <PlaceButtons
              place={busy ? null : place}
              picture={selected?.details}
              onPlace={setPlace}
              onReset={() => setPlace(old ?? null)}
            />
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
        </div>
        {/* Always in sight, also in a small window */}
        <div className="grid shrink-0 grid-cols-1 gap-2 border-t p-4">
          <div className="grid grid-cols-[1fr_auto] gap-2">
            <Button size="lg" disabled={busy || !selected || !place} onClick={() => void save(photo?.name ?? null)}>
              <ImageDown /> {t(photo ? "photo.saveChanges" : "photo.save")}
            </Button>
            <UndoButton size="lg" disabled={busy || !history.canUndo} onUndo={undo} />
          </div>
          {photo && selected && (
            <div className="grid grid-cols-[1fr_auto] gap-2">
              <Button variant="outline" disabled={busy || !place} onClick={() => void save(null)}>
                {t("photo.saveNew")}
              </Button>
              <Button variant="outline" disabled={busy} onClick={() => void pick(selected.item)}>
                {t("photo.close")}
              </Button>
            </div>
          )}
          <Message message={message} />
          {file && (
            <Button variant="outline" onClick={() => revealItemInDir(file).catch(fail)}>
              <FolderOpen /> {t("photo.folder")}
            </Button>
          )}
        </div>
      </aside>
    </div>
  );
}
