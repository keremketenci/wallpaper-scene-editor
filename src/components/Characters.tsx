import { useCallback, useEffect, useRef, useState } from "react";
import { Cigarette, FolderOpen, Pencil, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { BringBack } from "@/components/BringBack";
import { useConfirm } from "@/components/Confirm";
import { enlarger } from "@/components/Enlarger";
import { Info } from "@/components/Info";
import { ItemsPanel } from "@/components/ItemsPanel";
import { Message, type MessageContent } from "@/components/Message";
import { BackgroundTools, BrushTools, useBrush, useOriginal, ZoomTools } from "@/components/PictureTools";
import { NameField } from "@/components/NameField";
import { PictureView, type PictureViewHandle } from "@/components/PictureView";
import { PlaceButtons } from "@/components/PlaceButtons";
import { ScreenPreview } from "@/components/ScreenPreview";
import { VersionList } from "@/components/VersionList";
import {
  backend,
  loadImage,
  pictureUrl,
  problemText,
  type Details,
  type Editing,
  type Place,
  type Removed,
  type Version,
} from "@/lib/backend";
import { cssColor } from "@/lib/color";
import { useItems } from "@/lib/items";
import { autoLabel, slug, versionNames } from "@/lib/names";
import { Retouched } from "@/lib/retouch";
import { CHECK_COLOR } from "@/lib/screen";
import { useBusy, useProject } from "@/project/ProjectContext";
import { Button } from "@/shadcn/ui/button";
import { Input } from "@/shadcn/ui/input";
import { ToggleGroup, ToggleGroupItem } from "@/shadcn/ui/toggle-group";

interface Selected {
  item: Version;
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

type Mode = "place" | "clean" | "items";

interface CharactersProps {
  /** Version to show, changed when a new one was added. */
  selectedKey: string | null;
  onSelect: (key: string | null) => void;
  /** Counts up when a picture was changed, so the small ones are loaded again. */
  saves: number;
  onSaved: () => void;
}

export function Characters({ selectedKey, onSelect, saves, onSaved }: CharactersProps) {
  const { t } = useTranslation();
  const confirm = useConfirm();
  const { overview, revision, reload, guard } = useProject();
  const [selected, setSelected] = useState<Selected | null>(null);
  const [version, setVersion] = useState("");
  const [label, setLabel] = useState("");
  const [place, setPlace] = useState<Place | null>(null);
  const [edit, setEdit] = useState<Edit | null>(null);
  const [mode, setMode] = useState<Mode>("place");
  const items = useItems();
  const [limit, setLimit] = useState(60);
  const [shadow, setShadow] = useState(true);
  const [checkColor, setCheckColor] = useState(false);
  const [busy, setBusy] = useBusy("characters");
  const [message, setMessage] = useState<MessageContent | null>(null);
  const [needsEnlarger, setNeedsEnlarger] = useState(false);

  const page = useRef<HTMLDivElement>(null);
  const view = useRef<PictureViewHandle>(null);
  const pictures = useRef(0);
  const brush = useBrush(edit, busy, view, edit !== null && mode === "clean", page);

  const versions = overview?.versions ?? [];
  const old = selected?.details?.place;
  const moved = place !== null && !!old && (place.x !== old.x || place.y !== old.y || place.scale !== old.scale);
  const renamed = selected !== null && label.trim() !== selected.item.label;
  const versionRenamed = selected !== null && version.trim() !== selected.item.version;
  /** Another version of this pose has this name. */
  const taken =
    versionRenamed &&
    versions.some(
      (v) => v.id !== selected.item.id && v.key === `${selected.item.key.replace(/[^/]*$/, "")}${slug(version)}`,
    );
  const itemsChanged =
    edit !== null && JSON.stringify([items.tip, items.items]) !== JSON.stringify([edit.cut.tip, edit.cut.items]);
  const edited = edit !== null && (edit.recut || brush.strokes.length > 0 || itemsChanged);
  const changed = moved || renamed || versionRenamed || edited;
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
    items.clear();
  };

  const wanted = useRef("");
  const show = useCallback(
    async (item: Version) => {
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
        setVersion(item.version);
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
    const there = selected !== null && versions.some((v) => v.key === selected.item.key);
    if ((changed || edit) && there) return;
    if (edit) {
      // Its folder is gone
      stopEditing();
      setMessage(null);
    }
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

  const pick = async (item: Version) => {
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

  const startEditing = (first: Mode) =>
    work(async () => {
      if (!selected) return;
      setMessage({ kind: "busy", text: t("characters.opening") });
      const cut = await backend.editVersion(selected.item.key);
      await draw(cut, false);
      items.load(cut.items, cut.tip);
      setLimit(cut.limit);
      setShadow(true);
      setMode(first);
      setCheckColor(first === "clean");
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
        await backend.saveEdit(key, brush.strokes, items.tip, items.items);
        onSaved();
      }
      const now =
        moved || renamed || versionRenamed
          ? await backend.changeVersion(
              key,
              versionRenamed ? version.trim() : null,
              renamed ? label.trim() : null,
              moved ? place : null,
            )
          : key;
      if (now !== key) onSaved();
      stopEditing();
      const next = (await reload())?.versions.find((v) => v.key === now);
      onSelect(now);
      if (next) await show(next);
      setMessage({ kind: "done", text: t("characters.saved") });
    });

  /** The name in Wallpaper Engine follows as long as nobody typed another one. */
  const nameVersion = (next: string) => {
    const automatic = (name: string) => selected && autoLabel({ ...selected.item, version: name.trim() || "Original" });
    if (label.trim() === automatic(version)) setLabel(automatic(next) ?? label);
    setVersion(next);
  };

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

  /** Unfinished work here would be lost. */
  const mayBringBack = async () => {
    if (changed && !(await discard())) return false;
    stopEditing();
    setMessage(null);
    if (selected) await show(selected.item);
    return true;
  };

  const bringBack = (item: Removed) =>
    work(async () => {
      setMessage({ kind: "busy", text: t("bringBack.working") });
      const key = await backend.restore(item.name);
      onSaved();
      const next = (await reload())?.versions.find((v) => v.key === key);
      onSelect(key);
      if (next) await show(next);
      setMessage({ kind: "done", text: t(item.edit ? "bringBack.doneEdit" : "bringBack.done", { name: next?.label }) });
    });

  const details = selected?.details;
  const names = selected && versionNames(selected.item, versions.filter((v) => v.id !== selected.item.id));
  const color = edit && checkColor ? CHECK_COLOR : cssColor(overview?.background ?? [21, 33, 31]);
  const before = useOriginal(edit?.retouched);
  const image = edit?.retouched.canvas ?? selected?.image ?? null;
  return (
    <div ref={page} className="flex h-full">
      <VersionList
        label={t("tabs.characters")}
        versions={versions}
        current={selected?.item.key}
        disabled={busy}
        revision={saves}
        onPick={(item) => void pick(item)}
      />

      <section className="flex min-w-0 flex-1 flex-col">
        {edit && (
          <div className="flex min-h-12 shrink-0 flex-wrap items-center gap-x-3 gap-y-1.5 border-b px-3 py-1.5 text-sm">
            <ToggleGroup
              variant="outline"
              size="sm"
              spacing={0}
              value={[mode]}
              onValueChange={([next]) => {
                if (!next) return;
                setMode(next as Mode);
                setCheckColor(next === "clean");
              }}
            >
              <ToggleGroupItem value="clean">{t("tools.clean")}</ToggleGroupItem>
              <ToggleGroupItem value="items">{t("tools.items")}</ToggleGroupItem>
              <ToggleGroupItem value="place">{t("tools.place")}</ToggleGroupItem>
            </ToggleGroup>
            {mode === "clean" && <BrushTools brush={brush} />}
            {mode !== "place" && <ZoomTools view={view} hint={mode === "items"} />}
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
                ? { ...brush.drawing, items: items.items, before }
                : items.drawing(edit.cut.width, edit.cut.height, busy))}
            />
          ) : (
            <ScreenPreview
              image={image}
              width={details?.width ?? 0}
              height={details?.height ?? 0}
              center={edit?.cut.center ?? details?.center ?? 0}
              place={place}
              items={edit ? items.items : details?.items}
              background={color}
              onPlace={(p) => !busy && setPlace(p)}
            />
          )}
        </div>
      </section>

      <aside className="flex w-80 shrink-0 flex-col gap-5 overflow-y-auto border-l p-4">
        {selected && (
          <>
            <section className="space-y-2">
              <h2 className="flex items-center gap-1 text-sm font-medium">
                {t("characters.version")}
                <Info text={t("characters.versionHint")} />
              </h2>
              <NameField
                label={t("add.version")}
                value={version}
                known={names?.known ?? []}
                more={{ label: t("add.otherVersions"), names: names?.others ?? [], on: true }}
                taken={names?.taken}
                disabled={busy}
                onChange={nameVersion}
              />
              {taken && (
                <p className="text-xs text-destructive">{t("problems.versionExists", { detail: version.trim() })}</p>
              )}
            </section>
            <label className="space-y-2 text-sm font-medium">
              {t("characters.name")}
              <Input className="mt-2 font-normal" value={label} disabled={busy} onChange={(e) => setLabel(e.target.value)} />
            </label>
            <section className="space-y-2">
              <h2 className="flex items-center gap-1 text-sm font-medium">
                {t("characters.position")}
                <Info text={t("place.hint")} />
              </h2>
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
                <h2 className="flex items-center gap-1 text-sm font-medium">
                  {t("characters.edit")}
                  {!edit && <Info text={t("characters.editHint")} />}
                </h2>
                {edit ? (
                  <>
                    <ItemsPanel
                      items={items}
                      cut={edit.cut}
                      smoke={overview?.smoke ?? false}
                      disabled={busy}
                      onAdded={() => {
                        setMode("items");
                        setCheckColor(false);
                      }}
                    />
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
                    <Button variant="outline" className="w-full" disabled={busy} onClick={() => void startEditing("clean")}>
                      <Pencil /> {t("characters.edit")}
                    </Button>
                    <Button variant="outline" className="w-full" disabled={busy} onClick={() => void startEditing("items")}>
                      <Cigarette /> {t("characters.items")}
                    </Button>
                  </>
                )}
              </section>
            )}
            {details?.smoke && !edit && (
              <section className="space-y-1 text-sm">
                <h2 className="font-medium">{t("characters.cigarette")}</h2>
                <p className="text-xs text-muted-foreground">
                  {t(details.switchable ? "characters.switchable" : "characters.smokeOnly")}
                </p>
              </section>
            )}
            <Button size="lg" disabled={busy || !changed || !label.trim() || !slug(version) || taken} onClick={() => void save()}>
              {t("characters.save")}
            </Button>
          </>
        )}
        <Message message={message} />
        {needsEnlarger && <enlarger.Hint />}
        <div className="mt-auto grid gap-2">
          {selected && (
            <Button variant="outline" onClick={() => backend.showFolder(selected.item.key).catch(fail)}>
              <FolderOpen /> {t("characters.folder")}
            </Button>
          )}
          <BringBack disabled={busy} onOpen={mayBringBack} onPick={(item) => void bringBack(item)} />
          {selected && (
            <Button variant="destructive" disabled={busy} onClick={() => void remove()}>
              <Trash2 /> {t("characters.remove")}
            </Button>
          )}
        </div>
      </aside>
    </div>
  );
}
