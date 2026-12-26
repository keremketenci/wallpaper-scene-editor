import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { FolderOpen, Pencil, Star, Trash2, Undo2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { AccessoryList } from "@/components/AccessoryList";
import { AddAccessory } from "@/components/AddAccessory";
import { BringBack } from "@/components/BringBack";
import { CigaretteCard } from "@/components/CigaretteCard";
import { useConfirm } from "@/components/Confirm";
import { CopyDialog, copyTargets } from "@/components/CopyDialog";
import { enlarger } from "@/components/Enlarger";
import { Info } from "@/components/Info";
import { Message, type MessageContent } from "@/components/Message";
import { BackgroundTools, BrushTools, NO_STROKES, useBrush, useOriginal, ZoomTools } from "@/components/PictureTools";
import { NameField } from "@/components/NameField";
import { PictureView, type PictureViewHandle } from "@/components/PictureView";
import { PlaceButtons } from "@/components/PlaceButtons";
import { ScreenPreview } from "@/components/ScreenPreview";
import { UndoButton } from "@/components/UndoButton";
import { VersionList } from "@/components/VersionList";
import {
  backend,
  loadImage,
  nextRevision,
  pictureUrl,
  problemText,
  type Accessory,
  type Details,
  type Editing,
  type Place,
  type Removed,
  type Version,
} from "@/lib/backend";
import { dressed, loadWardrobe, placeOf, type Wardrobe } from "@/lib/accessories";
import { cssColor } from "@/lib/color";
import { useCopy } from "@/lib/copy";
import { useHistory, useUndoKey } from "@/lib/history";
import { closeUp, NO_ITEMS, useItems } from "@/lib/items";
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
  /** Its picture without what can be taken off, null if there is nothing. */
  wardrobe: Wardrobe | null;
}

/** The picture is open for editing. */
interface Edit {
  cut: Editing;
  retouched: Retouched;
  /** The background was removed again. */
  recut: boolean;
}

type Mode = "place" | "clean";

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
  const [accessories, setAccessories] = useState<Accessory[]>([]);
  /** The accessory that is moved with the mouse, or the cigarette. */
  const [moving, setMoving] = useState<number | "cigarette" | null>(null);
  /** Looking for another accessory on two pictures. "chosen": there is something to lose. */
  const [adding, setAdding] = useState<"no" | "open" | "chosen">("no");
  /** Not another one: the one that is painted again. */
  const [repainted, setRepainted] = useState<Accessory | undefined>();
  const grab = useRef<[number, number] | null>(null);
  const [limit, setLimit] = useState(60);
  const [shadow, setShadow] = useState(true);
  const [checkColor, setCheckColor] = useState(false);
  const [busy, setBusy] = useBusy("characters");
  const [message, setMessage] = useState<MessageContent | null>(null);
  const [needsEnlarger, setNeedsEnlarger] = useState(false);
  const { copy, takeBack, canTakeBack } = useCopy("characters", setMessage);
  /** The accessory that will be copied, or the cigarette, while asking for the versions. */
  const [copying, setCopying] = useState<number | "cigarette" | null>(null);
  const nameOf = (id: typeof copying) =>
    id === "cigarette" ? t("items.cigarette") : accessories.find((a) => a.id === id)?.name.trim();

  const page = useRef<HTMLDivElement>(null);
  /** The message at the end of the side. */
  const foot = useRef<HTMLDivElement>(null);
  const view = useRef<PictureViewHandle>(null);
  const brush = useBrush(edit, busy, view, edit !== null && mode === "clean", page);
  const history = useHistory(
    {
      place, version, label, accessories,
      items: items.items, tip: items.tip, inPicture: items.inPicture, smoke: items.smoke,
      strokes: brush.strokes,
    },
    (old) => {
      setPlace(old.place);
      setVersion(old.version);
      setLabel(old.label);
      setAccessories(old.accessories);
      items.restore(old);
      brush.restore(old.strokes);
    },
  );
  const undo = () => {
    if (busy) return;
    setMessage((m) => (m?.kind === "done" ? null : m));
    history.undo();
  };
  useUndoKey(page, undo);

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
    !!selected?.details &&
    JSON.stringify([items.tip, items.items, items.smoke]) !==
      JSON.stringify([selected.details.tip, selected.details.items, selected.details.smoke]);
  const edited = edit !== null && (edit.recut || brush.strokes.length > 0);
  const accessoriesChanged =
    selected !== null && JSON.stringify(accessories) !== JSON.stringify(selected.details?.accessories ?? []);
  const changed = moved || renamed || versionRenamed || edited || itemsChanged || accessoriesChanged || adding === "chosen";
  guard.current.editing = changed;

  const fail = useCallback(
    (e: unknown) => {
      setMessage({ kind: "problem", text: problemText(e, t) });
      setNeedsEnlarger((e as { code?: string } | null)?.code === "enlargerMissing");
    },
    [t],
  );

  const stopEditing = () => {
    history.rewrite((old) => ({ ...old, strokes: NO_STROKES }));
    setEdit(null);
    setMode("place");
    setCheckColor(false);
    brush.clear();
    setAdding("no");
  };

  const wanted = useRef("");
  const show = useCallback(
    async (item: Version) => {
      wanted.current = item.key;
      let details: Details | null = null;
      try {
        const n = nextRevision();
        const image = await loadImage(pictureUrl(`version/${item.key}`, n));
        let wardrobe: Wardrobe | null = null;
        try {
          details = await backend.versionDetails(item.key);
          if (details.accessories.length) wardrobe = await loadWardrobe(item.key, details.accessories, n);
        } catch (e) {
          if (wanted.current === item.key) fail(e);
        }
        if (wanted.current !== item.key) return; // another one was clicked meanwhile
        history.opened(false);
        setSelected({ item, details, image, wardrobe });
        setAccessories(details?.accessories ?? []);
        items.load(details?.items ?? NO_ITEMS, details?.tip ?? null, details?.smoke);
        setMoving(null);
        setAdding("no");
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
    if ((changed || edit || adding !== "no") && there) return;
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
    const n = nextRevision();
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
      setMoving(null);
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
      const shape = await backend.recut(next.limit, next.shadow);
      await draw({ ...edit.cut, ...shape }, true);
      setMessage({ kind: "info", text: t("characters.recutHint") });
    });

  const cancelEditing = async () => {
    if (edited && !(await discard())) return;
    stopEditing();
    setMessage(null);
  };

  /** Returns the key it has then, null if that did not work. */
  const save = async () => {
    let saved: string | null = null;
    await work(async () => {
      if (!selected) return;
      const { key } = selected.item;
      setMessage({ kind: "busy", text: t("characters.saving") });
      if (edited) {
        await backend.saveEdit(key, brush.strokes, items.tip, items.items, items.smoke);
        onSaved();
      } else if (itemsChanged) {
        await backend.saveItems(key, items.tip, items.items, items.smoke);
        onSaved();
      }
      if (accessoriesChanged) {
        await backend.saveAccessories(key, accessories);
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
      saved = now;
      setMessage({ kind: "done", text: t("characters.saved") });
    });
    return saved;
  };

  const copyAccessory = async (id: number | "cigarette", to: string[]) => {
    setCopying(null);
    const name = nameOf(id);
    const key = changed ? await save() : selected?.item.key;
    if (!key || !name) return;
    // The list of accessories may be long, and the message is below it
    const look = () => requestAnimationFrame(() => foot.current?.scrollIntoView({ block: "nearest" }));
    look();
    await work(async () => {
      await copy(key, id === "cigarette" ? id : { accessory: id }, name, to);
      onSaved();
    });
    look();
  };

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
      // First the new list: the next one is picked from it, never the one that is gone
      await reload();
      onSelect(null);
      setMessage({ kind: "done", text: t("characters.removed", { name }) });
    });
  };

  /** Right away, whatever is being changed here stays open. */
  const makeDefault = (start: boolean) =>
    work(async () => {
      if (!selected) return;
      const { key, label, version, character } = selected.item;
      await backend.makeDefault(key, start);
      await reload();
      setMessage({ kind: "done", text: t(start ? "default.startDone" : "default.firstDone", { name: start ? label : version, character }) });
    });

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

  /** Everything else is saved or dropped first: this is saved right away. `id`: one that is there already. */
  const paintAccessory = async (id?: number) => {
    if (changed) {
      if (!(await discard())) return;
      if (selected) await show(selected.item);
    }
    setMessage(null);
    setRepainted(selected?.details?.accessories.find((a) => a.id === id));
    setAdding("open");
  };

  const details = selected?.details;
  /** As it is in the wallpaper now, `selected` stays the same while something is being changed. */
  const now = versions.find((v) => v.key === selected?.item.key);
  const alone = versions.filter((v) => v.character === now?.character).length < 2;
  const names = selected && versionNames(selected.item, versions.filter((v) => v.id !== selected.item.id));
  const targets = selected ? copyTargets(selected.item, versions) : [];
  const unnamed = accessories.some((a) => !a.name.trim());
  const cannotSave = !label.trim() || !slug(version) || taken || unnamed;
  const color = edit && checkColor ? CHECK_COLOR : cssColor(overview?.background ?? [21, 33, 31]);
  const before = useOriginal(edit?.retouched);
  const wardrobe = selected?.wardrobe;
  const worn = useMemo(() => wardrobe && dressed(wardrobe, accessories), [wardrobe, accessories]);
  const image = edit?.retouched.canvas ?? worn ?? selected?.image ?? null;
  const smoke = overview?.smoke ? items.wisp(place?.scale) : null;
  const smoking = moving === "cigarette" && items.there && !edit;
  const held = moving === null ? undefined : accessories.find((a) => a.id === moving);
  if (selected && adding !== "no") {
    const pose = selected.item.key.replace(/[^/]*$/, "");
    const leave = async () => {
      if (adding === "chosen" && !(await discard())) return;
      setAdding("no");
      setMessage(null);
    };
    return (
      <div className="flex h-full">
        <AddAccessory
          version={selected.item}
          accessory={repainted}
          others={versions.filter((v) => v.id !== selected.item.id && v.key.startsWith(pose))}
          folder={overview?.root}
          background={cssColor(overview?.background ?? [21, 33, 31])}
          busy={busy}
          onBusy={setBusy}
          onChanged={(some) => setAdding(some ? "chosen" : "open")}
          onCancel={() => void leave()}
          onDone={() => {
            setAdding("no");
            onSaved();
            setMessage({ kind: "done", text: t(repainted ? "accessories.changed" : "accessories.added") });
            void reload();
            void show(selected.item);
          }}
        />
      </div>
    );
  }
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
        <div className="flex min-h-12 shrink-0 flex-wrap items-center gap-x-3 gap-y-1.5 border-b px-3 py-1.5 text-sm">
          {edit && (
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
              <ToggleGroupItem value="place">{t("tools.place")}</ToggleGroupItem>
            </ToggleGroup>
          )}
          <UndoButton disabled={busy || !history.canUndo} onUndo={undo} />
          {edit && mode === "clean" && <BrushTools brush={brush} />}
          {(edit ? mode !== "place" : held || smoking) && <ZoomTools view={view} hint={!edit} />}
        </div>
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
              {...brush.drawing}
              items={items.items}
              smoke={smoke}
              before={before}
            />
          ) : smoking && details ? (
            <PictureView
              ref={view}
              image={image}
              width={details.width}
              height={details.height}
              background={color}
              {...items.drawing(details.width, details.height, busy)}
              smoke={smoke}
            />
          ) : held && details ? (
            <PictureView
              ref={view}
              image={image}
              width={details.width}
              height={details.height}
              background={color}
              overlay={(context, at) => {
                const [left, top, w, h] = placeOf(held);
                const [[x, y], [right, bottom]] = [at([left, top]), at([left + w, top + h])];
                context.setLineDash([5, 4]);
                context.strokeStyle = "#00ff66";
                context.strokeRect(x, y, right - x, bottom - y);
                context.setLineDash([]);
              }}
              onPress={([x, y]) => (grab.current = busy ? null : [held.moved[0] - x, held.moved[1] - y])}
              onDrag={([x, y]) => {
                const from = grab.current;
                if (!from) return;
                const next: [number, number] = [Math.round(x + from[0]), Math.round(y + from[1])];
                setAccessories((all) => all.map((a) => (a.id === held.id ? { ...a, moved: next } : a)));
              }}
              onRelease={() => (grab.current = null)}
            />
          ) : (
            <ScreenPreview
              image={image}
              width={details?.width ?? 0}
              height={details?.height ?? 0}
              center={edit?.cut.center ?? details?.center ?? 0}
              place={place}
              items={items.items}
              smoke={smoke}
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
            <section className="space-y-2">
              <h2 className="flex items-center gap-1 text-sm font-medium">
                {t("characters.name")}
                <Info text={t("characters.nameHint")} />
              </h2>
              <Input
                aria-label={t("characters.name")}
                value={label}
                disabled={busy}
                onChange={(e) => setLabel(e.target.value)}
              />
            </section>
            {details && now && (
              <section className="space-y-2">
                <h2 className="flex items-center gap-1 text-sm font-medium">
                  {t("default.title")}
                  <Info text={t("default.hint")} />
                </h2>
                {now.start ? (
                  <p className="flex items-center gap-2 text-sm">
                    <Star className="size-4 shrink-0 fill-current text-amber-500" /> {t("default.start")}
                  </p>
                ) : (
                  <>
                    <Button variant="outline" className="w-full" disabled={busy} onClick={() => void makeDefault(true)}>
                      <Star /> {t("default.makeStart")}
                    </Button>
                    {!alone &&
                      (now.first ? (
                        <p className="flex items-center gap-2 text-sm text-muted-foreground">
                          <Star className="size-4 shrink-0" /> {t("default.first", { name: now.character })}
                        </p>
                      ) : (
                        <Button
                          variant="outline"
                          className="h-auto min-h-8 w-full py-1.5 whitespace-normal"
                          disabled={busy}
                          onClick={() => void makeDefault(false)}
                        >
                          {t("default.makeFirst", { name: now.character })}
                        </Button>
                      ))}
                  </>
                )}
              </section>
            )}
            <section className="space-y-2">
              <h2 className="flex items-center gap-1 text-sm font-medium">
                {t("characters.position")}
                <Info text={t("place.hint")} />
              </h2>
              <PlaceButtons
                place={busy ? null : place}
                picture={edit?.cut ?? details}
                onPlace={setPlace}
                onReset={() => setPlace(old ?? null)}
              />
            </section>
            {details && !edit && (
              <AccessoryList
                accessories={accessories}
                moving={smoking ? null : (moving as number | null)}
                disabled={busy}
                onChange={setAccessories}
                onMove={(id) => {
                  setMoving(id);
                  const a = accessories.find((a) => a.id === id);
                  if (!a) return;
                  if (!a.on) setAccessories(accessories.map((other) => (other === a ? { ...a, on: true } : other)));
                  const [left, top, w, h] = placeOf(a);
                  // After the picture is there
                  requestAnimationFrame(() =>
                    requestAnimationFrame(() => view.current?.show(left - w, top - h, 3 * w, 3 * h)),
                  );
                }}
                onPaint={(id) => void paintAccessory(id)}
                onCopy={targets.length ? setCopying : undefined}
                onAdd={() => void paintAccessory()}
              >
                <CigaretteCard
                  items={items}
                  picture={details}
                  smoke={overview?.smoke ?? false}
                  cutOut={details.cutOut}
                  moving={smoking}
                  disabled={busy}
                  onCopy={targets.length ? () => setCopying("cigarette") : undefined}
                  onMove={(start) => {
                    setMoving(start ? "cigarette" : smoking ? null : moving);
                    if (!start) return;
                    const area = closeUp(items.items[0], details);
                    // After the picture is there
                    requestAnimationFrame(() => requestAnimationFrame(() => view.current?.show(...area)));
                  }}
                />
              </AccessoryList>
            )}
            {details && (
              <section className="space-y-2">
                <h2 className="flex items-center gap-1 text-sm font-medium">
                  {t("characters.edit")}
                  {!edit && <Info text={t("characters.editHint")} />}
                </h2>
                {edit ? (
                  <>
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
                  <Button variant="outline" className="w-full" disabled={busy} onClick={() => void startEditing()}>
                    <Pencil /> {t("characters.edit")}
                  </Button>
                )}
              </section>
            )}
            <Button size="lg" disabled={busy || !changed || cannotSave} onClick={() => void save()}>
              {t("characters.save")}
            </Button>
          </>
        )}
        <div ref={foot} className="grid gap-2 empty:hidden">
          <Message message={message} />
          {canTakeBack && (
            <Button
              variant="outline"
              disabled={busy || changed || !!edit}
              onClick={() => void work(async () => {
                await takeBack();
                onSaved();
              })}
            >
              <Undo2 /> {t("copy.takeBack")}
            </Button>
          )}
        </div>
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
      {copying !== null && (
        <CopyDialog
          title={t("accessories.copyTitle", { name: nameOf(copying) })}
          character={selected?.item.character ?? ""}
          text={t(copying === "cigarette" ? "items.copyText" : "accessories.copyText")}
          targets={targets}
          unsaved={changed}
          revision={saves}
          onCancel={() => setCopying(null)}
          onCopy={(keys) => void copyAccessory(copying, keys)}
        />
      )}
    </div>
  );
}
