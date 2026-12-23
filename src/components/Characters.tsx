import { useCallback, useEffect, useRef, useState } from "react";
import { FolderOpen, Pencil, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useConfirm } from "@/components/Confirm";
import { EnlargerHint } from "@/components/Enlarger";
import { Message, type MessageContent } from "@/components/Message";
import { BackgroundTools, BrushTools, useBrush, ZoomTools } from "@/components/PictureTools";
import { PictureView, type PictureViewHandle } from "@/components/PictureView";
import { PlaceButtons } from "@/components/PlaceButtons";
import { ScreenPreview } from "@/components/ScreenPreview";
import {
  backend,
  loadImage,
  pictureUrl,
  problemText,
  type Details,
  type Editing,
  type Item,
  type Place,
  type Point,
} from "@/lib/backend";
import { Retouched } from "@/lib/retouch";
import { CHECK_COLOR, cssColor } from "@/lib/screen";
import { useProject } from "@/project/ProjectContext";
import { Button } from "@/shadcn/ui/button";
import { Input } from "@/shadcn/ui/input";
import { ToggleGroup, ToggleGroupItem } from "@/shadcn/ui/toggle-group";

interface Selected {
  item: Item;
  /** null if the version has no layer in the wallpaper (removed in the editor). */
  details: Details | null;
  image: HTMLImageElement;
}

/** The picture is open for editing. */
interface Edit {
  cut: Editing;
  retouched: Retouched;
  /** The background was removed again. */
  recut: boolean;
}

type Mode = "place" | "clean" | "tip";

/** Groups in the order of the list, which the backend already sorted. */
function group<T>(list: T[], key: (item: T) => string): [string, T[]][] {
  const groups = new Map<string, T[]>();
  for (const item of list) groups.set(key(item), [...(groups.get(key(item)) ?? []), item]);
  return [...groups];
}

interface CharactersProps {
  /** Version to show, changed when a new one was added. */
  selectedKey: string | null;
  onSelect: (key: string | null) => void;
}

export function Characters({ selectedKey, onSelect }: CharactersProps) {
  const { t } = useTranslation();
  const confirm = useConfirm();
  const { overview, revision, reload, guard } = useProject();
  const [selected, setSelected] = useState<Selected | null>(null);
  const [label, setLabel] = useState("");
  const [place, setPlace] = useState<Place | null>(null);
  const [edit, setEdit] = useState<Edit | null>(null);
  const [mode, setMode] = useState<Mode>("place");
  const [tip, setTip] = useState<Point | null>(null);
  const [limit, setLimit] = useState(60);
  const [shadow, setShadow] = useState(true);
  const [checkColor, setCheckColor] = useState(false);
  /** Counts up when a picture was changed, so the small ones are loaded again. */
  const [saves, setSaves] = useState(0);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<MessageContent | null>(null);
  const [needsEnlarger, setNeedsEnlarger] = useState(false);

  const page = useRef<HTMLDivElement>(null);
  const view = useRef<PictureViewHandle>(null);
  const pictures = useRef(0);
  const brush = useBrush(edit, busy, view, page);

  const versions = overview?.versions ?? [];
  const old = selected?.details?.place;
  const moved = place !== null && !!old && (place.x !== old.x || place.y !== old.y || place.scale !== old.scale);
  const renamed = selected !== null && label.trim() !== selected.item.label;
  const edited = edit !== null && (edit.recut || brush.strokes.length > 0 || String(tip) !== String(edit.cut.tip));
  const changed = moved || renamed || edited;
  guard.current.editing = changed;

  const fail = useCallback(
    (e: unknown) => {
      setMessage({ kind: "problem", text: problemText(e, t) });
      setNeedsEnlarger((e as { code?: string } | null)?.code === "enlargerMissing");
    },
    [t],
  );

  const stopEditing = () => {
    setEdit(null);
    setMode("place");
    setCheckColor(false);
    brush.clear();
  };

  const wanted = useRef("");
  const show = useCallback(
    async (item: Item) => {
      wanted.current = item.key;
      let details: Details | null = null;
      try {
        const image = await loadImage(pictureUrl(`version/${item.key}`, ++pictures.current));
        try {
          details = await backend.versionDetails(item.key);
        } catch (e) {
          if (wanted.current === item.key) fail(e);
        }
        if (wanted.current !== item.key) return; // another one was clicked meanwhile
        setSelected({ item, details, image });
        setLabel(item.label);
        setPlace(details?.place ?? null);
      } catch (e) {
        if (wanted.current === item.key) fail(e);
      }
    },
    [fail],
  );

  // Follow the selection; reload it when the project changed and nothing is being edited here
  useEffect(() => {
    const item = versions.find((v) => v.key === selectedKey) ?? versions[0];
    if ((changed || edit) && selected && versions.some((v) => v.key === selected.item.key)) return;
    if (item) void show(item);
    else setSelected(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedKey, revision]);

  const discard = () =>
    confirm({
      title: t("characters.discardTitle"),
      text: t("characters.discardText", { name: selected?.item.label }),
      action: t("characters.discard"),
    });

  const pick = async (item: Item) => {
    if (busy || item.key === selected?.item.key || (changed && !(await discard()))) return;
    setMessage(null);
    stopEditing();
    onSelect(item.key);
    void show(item);
  };

  const work = async (action: () => Promise<void>) => {
    setBusy(true);
    try {
      await action();
    } catch (e) {
      fail(e);
    }
    setBusy(false);
  };

  /** Loads the pictures of the edit again and draws the brush lines on top. */
  const draw = async (cut: Editing, recut: boolean) => {
    const n = ++pictures.current;
    const [cutout, plain] = await Promise.all([
      loadImage(pictureUrl("edit/cutout", n)),
      loadImage(pictureUrl("edit/plain", n)),
    ]);
    const retouched = new Retouched(cut, cutout, plain);
    retouched.redraw(brush.strokes);
    setEdit({ cut, retouched, recut });
  };

  const startEditing = () =>
    work(async () => {
      if (!selected) return;
      setMessage({ kind: "busy", text: t("characters.opening") });
      const cut = await backend.editVersion(selected.item.key);
      await draw(cut, false);
      setTip(cut.tip);
      setLimit(cut.limit);
      setShadow(true);
      setMode("clean");
      setCheckColor(true);
      setMessage({ kind: "info", text: t("characters.editing") });
    });

  const cutAgain = (change: { limit?: number; shadow?: boolean }) =>
    work(async () => {
      if (!edit) return;
      const next = { limit, shadow, ...change };
      setShadow(next.shadow);
      setMessage({ kind: "busy", text: t("characters.cutting") });
      const center = await backend.recut(next.limit, next.shadow);
      await draw({ ...edit.cut, center }, true);
      setMessage({ kind: "info", text: t("characters.recutHint") });
    });

  const cancelEditing = async () => {
    if (edited && !(await discard())) return;
    stopEditing();
    setMessage(null);
  };

  const save = () =>
    work(async () => {
      if (!selected) return;
      const { key } = selected.item;
      setMessage({ kind: "busy", text: t("characters.saving") });
      if (edited) {
        await backend.saveEdit(key, brush.strokes, tip);
        setSaves((n) => n + 1);
      }
      if (moved || renamed) await backend.changeVersion(key, renamed ? label.trim() : null, moved ? place : null);
      stopEditing();
      const next = (await reload())?.versions.find((v) => v.key === key);
      if (next) await show(next);
      setMessage({ kind: "done", text: t("characters.saved") });
    });

  const remove = async () => {
    if (!selected) return;
    const { key, label: name } = selected.item;
    const yes = await confirm({
      title: t("characters.removeTitle", { name }),
      text: t("characters.removeText"),
      action: t("characters.remove"),
    });
    if (!yes) return;
    await work(async () => {
      await backend.removeVersion(key);
      stopEditing();
      setSelected(null);
      onSelect(null);
      await reload();
      setMessage({ kind: "done", text: t("characters.removed", { name }) });
    });
  };

  const details = selected?.details;
  const color = edit && checkColor ? CHECK_COLOR : cssColor(overview?.background ?? [21, 33, 31]);
  const image = edit?.retouched.canvas ?? selected?.image ?? null;
  return (
    <div ref={page} className="flex h-full">
      <nav className="w-72 shrink-0 overflow-y-auto border-r p-3" aria-label={t("tabs.characters")}>
        {group(versions, (v) => v.character).map(([character, poses]) => (
          <section key={character} className="mb-4">
            <h2 className="px-2 pb-1 text-sm font-semibold">{character}</h2>
            {group(poses, (v) => v.pose).map(([pose, items]) => (
              <div key={pose} className="mb-1">
                <h3 className="px-2 pt-1 text-xs text-muted-foreground">{pose}</h3>
                {items.map((item) => (
                  <button
                    key={item.key}
                    type="button"
                    disabled={busy}
                    aria-current={item.key === selected?.item.key}
                    className="flex w-full items-center gap-2 rounded-md px-2 py-1 text-left text-sm hover:bg-muted aria-current:bg-accent aria-current:font-medium"
                    onClick={() => void pick(item)}
                  >
                    <span className="flex size-10 shrink-0 items-center justify-center overflow-hidden rounded bg-neutral-800">
                      <img
                        src={pictureUrl(`small/${item.key}`, saves)}
                        alt=""
                        loading="lazy"
                        className="max-h-full max-w-full"
                      />
                    </span>
                    {item.version}
                  </button>
                ))}
              </div>
            ))}
          </section>
        ))}
      </nav>

      <section className="flex min-w-0 flex-1 flex-col">
        {edit && (
          <div className="flex min-h-12 shrink-0 flex-wrap items-center gap-x-3 gap-y-1.5 border-b px-3 py-1.5 text-sm">
            <ToggleGroup
              variant="outline"
              size="sm"
              spacing={0}
              value={[mode]}
              onValueChange={([next]) => next && setMode(next as Mode)}
            >
              <ToggleGroupItem value="clean">{t("tools.clean")}</ToggleGroupItem>
              {edit.cut.tip && <ToggleGroupItem value="tip">{t("tools.tip")}</ToggleGroupItem>}
              <ToggleGroupItem value="place">{t("tools.place")}</ToggleGroupItem>
            </ToggleGroup>
            {mode === "clean" && <BrushTools brush={brush} />}
            {mode !== "place" && <ZoomTools view={view} hint={mode === "tip"} />}
          </div>
        )}
        <div className="relative min-h-0 flex-1 bg-neutral-800">
          {versions.length === 0 && (
            <p className="absolute inset-x-0 top-1/3 z-10 text-center text-sm text-neutral-300">{t("characters.none")}</p>
          )}
          {edit && mode !== "place" ? (
            <PictureView
              ref={view}
              image={image}
              width={edit.cut.width}
              height={edit.cut.height}
              background={color}
              {...(mode === "clean"
                ? brush.drawing
                : {
                    marker: tip,
                    onPress: ([x, y]: Point) => {
                      if (busy || x < 0 || y < 0 || x >= edit.cut.width || y >= edit.cut.height) return;
                      setTip([Math.round(x), Math.round(y)]);
                    },
                  })}
            />
          ) : (
            <ScreenPreview
              image={image}
              width={details?.width ?? 0}
              height={details?.height ?? 0}
              center={edit?.cut.center ?? details?.center ?? 0}
              place={place}
              background={color}
              onPlace={(p) => !busy && setPlace(p)}
            />
          )}
        </div>
      </section>

      <aside className="flex w-80 shrink-0 flex-col gap-5 overflow-y-auto border-l p-4">
        {selected && (
          <>
            <label className="space-y-2 text-sm font-medium">
              {t("characters.name")}
              <Input className="mt-2 font-normal" value={label} disabled={busy} onChange={(e) => setLabel(e.target.value)} />
            </label>
            <section className="space-y-2">
              <h2 className="text-sm font-medium">{t("characters.position")}</h2>
              <PlaceButtons
                place={busy ? null : place}
                width={details?.width ?? 0}
                center={edit?.cut.center ?? details?.center ?? 0}
                onPlace={setPlace}
                onReset={() => setPlace(old ?? null)}
              />
            </section>
            {details && (
              <section className="space-y-2">
                <h2 className="text-sm font-medium">{t("characters.edit")}</h2>
                {edit ? (
                  <>
                    {mode === "tip" && <p className="text-xs text-muted-foreground">{t("characters.tipHint")}</p>}
                    <BackgroundTools
                      background={edit.cut.background}
                      checkColor={checkColor}
                      onCheckColor={setCheckColor}
                      limit={limit}
                      shadow={shadow}
                      disabled={busy}
                      onLimit={setLimit}
                      onCut={(change) => void cutAgain(change)}
                    />
                    <Button variant="outline" className="w-full" disabled={busy} onClick={() => void cancelEditing()}>
                      {t("characters.stopEdit")}
                    </Button>
                  </>
                ) : (
                  <>
                    <p className="text-xs text-muted-foreground">{t("characters.editHint")}</p>
                    <Button variant="outline" className="w-full" disabled={busy} onClick={() => void startEditing()}>
                      <Pencil /> {t("characters.edit")}
                    </Button>
                  </>
                )}
              </section>
            )}
            {details && !edit && overview?.smoke && (
              <section className="space-y-1 text-sm">
                <h2 className="font-medium">{t("characters.cigarette")}</h2>
                <p className="text-xs text-muted-foreground">
                  {t(!details.smoke ? "characters.noCigarette" : details.switchable ? "characters.switchable" : "characters.smokeOnly")}
                </p>
              </section>
            )}
            <Button size="lg" disabled={busy || !changed || !label.trim()} onClick={() => void save()}>
              {t("characters.save")}
            </Button>
          </>
        )}
        <Message message={message} />
        {needsEnlarger && <EnlargerHint />}
        {selected && (
          <div className="mt-auto grid gap-2">
            <Button variant="outline" onClick={() => backend.showFolder(selected.item.key).catch(fail)}>
              <FolderOpen /> {t("characters.folder")}
            </Button>
            <Button variant="destructive" disabled={busy} onClick={() => void remove()}>
              <Trash2 /> {t("characters.remove")}
            </Button>
          </div>
        )}
      </aside>
    </div>
  );
}
