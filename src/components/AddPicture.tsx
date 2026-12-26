import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen } from "lucide-react";
import { useTranslation } from "react-i18next";
import { CigaretteCard } from "@/components/CigaretteCard";
import { enlarger } from "@/components/Enlarger";
import { Info } from "@/components/Info";
import { Message, type MessageContent } from "@/components/Message";
import { NameField } from "@/components/NameField";
import { BackgroundTools, BrushTools, useBrush, useOriginal, ZoomTools } from "@/components/PictureTools";
import { PictureView, type PictureViewHandle } from "@/components/PictureView";
import { PlaceButtons } from "@/components/PlaceButtons";
import { ScreenPreview } from "@/components/ScreenPreview";
import { UndoButton } from "@/components/UndoButton";
import {
  backend,
  loadImage,
  nextRevision,
  pictureUrl,
  problemText,
  type Cut,
  type Names,
  type Picture,
  type Place,
  type Size,
} from "@/lib/backend";
import { autoLabel, knownSpelling, slug, versionNames } from "@/lib/names";
import { useHistory, useUndoKey } from "@/lib/history";
import { closeUp, following, useItems } from "@/lib/items";
import { Retouched } from "@/lib/retouch";
import { cssColor } from "@/lib/color";
import { CHECK_COLOR } from "@/lib/screen";
import { useBusy, useProject } from "@/project/ProjectContext";
import { Button } from "@/shadcn/ui/button";
import { Checkbox } from "@/shadcn/ui/checkbox";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/shadcn/ui/select";
import { ToggleGroup, ToggleGroupItem } from "@/shadcn/ui/toggle-group";

const SIZES: Size[] = ["full", "legs", "fill"];
const NO_NAMES: Names = { character: "", pose: "", version: "Original" };

interface Source {
  name: string;
  info: Picture;
  image: HTMLImageElement;
}

interface Result {
  cut: Cut;
  size: Size;
  retouched: Retouched;
}

interface AddPictureProps {
  onAdded: (key: string) => void;
  /** Pictures were dropped into the window, maybe while another page is open. */
  onDropped: () => void;
}

export function AddPicture({ onAdded, onDropped }: AddPictureProps) {
  const { t } = useTranslation();
  const { overview, reload, guard } = useProject();
  const [source, setSource] = useState<Source | null>(null);
  const [names, setNames] = useState<Names>(NO_NAMES);
  const items = useItems();
  const [size, setSize] = useState<Size>("full");
  const [limit, setLimit] = useState(60);
  const [shadow, setShadow] = useState(true);
  const [sharpen, setSharpen] = useState(true);
  const [result, setResult] = useState<Result | null>(null);
  const [place, setPlace] = useState<Place | null>(null);
  const [chosenMode, setMode] = useState<"place" | "clean" | "items">("place");
  const mode = chosenMode === "items" && !items.there ? "place" : chosenMode;
  const [checkColor, setCheckColor] = useState(false);
  const [busy, setBusy] = useBusy("add");
  const [message, setMessage] = useState<MessageContent | null>(null);
  const view = useRef<PictureViewHandle>(null);
  const page = useRef<HTMLDivElement>(null);
  const brush = useBrush(result, busy, view, result !== null && mode === "clean", page);
  const history = useHistory(
    {
      place, items: items.items, tip: items.tip, inPicture: items.inPicture, smoke: items.smoke,
      strokes: brush.strokes,
    },
    (old) => {
      setPlace(old.place);
      items.restore(old);
      brush.restore(old.strokes);
    },
  );
  const undo = () => {
    if (!busy && result) history.undo();
  };
  useUndoKey(page, undo);

  const versions = overview?.versions ?? [];
  const inbox = overview?.inbox ?? [];
  const spelled = knownSpelling(names, versions);
  const complete = [spelled.character, spelled.pose, spelled.version].every((n) => slug(n) !== "");
  const clear = source?.info.background === "clear";
  guard.current.adding = result !== null;

  const fail = useCallback(
    (e: unknown) => setMessage({ kind: "problem", text: problemText(e, t) }),
    [t],
  );

  /** Runs one slow step; everything else is locked meanwhile. Tells whether it worked. */
  const run = async (text: string, work: () => Promise<void>) => {
    let done = true;
    setBusy(true);
    setMessage({ kind: "busy", text });
    try {
      await work();
    } catch (e) {
      done = false;
      fail(e);
    }
    setBusy(false);
    return done;
  };

  const drop = () => {
    history.opened(false);
    setResult(null);
    setPlace(null);
    brush.clear();
    items.clear();
    setMode("place");
    setCheckColor(false);
  };

  const load = async (name: string, note?: MessageContent) => {
    drop();
    setShadow(true);
    await run(t("add.opening"), async () => {
      setSource(null);
      const info = await backend.openPicture(name);
      const image = await loadImage(pictureUrl("source", nextRevision()));
      setSource({ name, info, image });
      setSize(info.size);
      setLimit(info.limit);
      setSharpen(info.small);
      const kind = note?.kind ?? (info.background === "busy" ? "problem" : "info");
      const about = t(`background.${info.background}`);
      setMessage({ kind, text: note ? `${note.text}\n\n${about}` : about });
    });
  };

  // Open the first waiting picture, and another one when the current file disappears
  const current = source?.name;
  const opening = useRef(false);
  useEffect(() => {
    if (!overview || busy || opening.current || (current && inbox.includes(current))) return;
    if (inbox.length === 0) {
      if (source) {
        setSource(null);
        drop();
      }
      return;
    }
    // A picture that could not be opened stays selected instead of being tried forever
    if (!current && message?.kind === "problem") return;
    opening.current = true;
    void load(inbox[0], message?.kind === "done" ? message : undefined).finally(() => {
      opening.current = false;
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [overview, busy, current]);

  const importFiles = async (paths: string[]) => {
    if (guard.current.busy.size) return;
    let last: string | null = null;
    let problem: unknown = null;
    for (const path of paths) {
      try {
        last = await backend.importPicture(path);
      } catch (e) {
        problem = e;
      }
    }
    if (last && result) {
      // The one that is open is not finished yet
      await reload();
      setMessage({ kind: "info", text: t("add.waiting", { name: last }) });
    } else if (last) {
      opening.current = true;
      await reload();
      await load(last);
      opening.current = false;
    }
    if (problem) fail(problem);
  };
  const importLatest = useRef(importFiles);
  importLatest.current = importFiles;
  const droppedLatest = useRef(onDropped);
  droppedLatest.current = onDropped;
  useEffect(() => {
    const unlisten = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type !== "drop" || !payload.paths.length) return;
      droppedLatest.current();
      void importLatest.current(payload.paths);
    });
    return () => void unlisten.then((stop) => stop());
  }, []);

  const browse = async () => {
    const path = await open({
      defaultPath: overview?.root,
      filters: [{ name: t("add.pictures"), extensions: ["png", "jpg", "jpeg", "webp"] }],
    });
    if (path) await importFiles([path]);
  };

  const cut = async (change: { size?: Size; limit?: number; shadow?: boolean; clear?: boolean } = {}) => {
    const next = { size, limit, shadow, clear, ...change };
    const { clear: whole } = next;
    const text = whole ? (sharpen ? "add.enlarging" : "add.preparing") : result ? "add.cuttingAgain" : "add.cutting";
    return run(t(text), async () => {
      const done = await backend.cut(next.size, next.limit, next.shadow, sharpen);
      const n = nextRevision();
      const [cutout, plain] = await Promise.all([
        loadImage(pictureUrl("cutout", n)),
        loadImage(pictureUrl("plain", n)),
      ]);
      // Nothing exists behind a picture that was already transparent
      const original = whole ? cutout : plain;
      const retouched = new Retouched(done, cutout, original);
      retouched.redraw(brush.strokes);
      // Keep the place chosen by hand as long as the same part of the picture is used
      const same = result?.size === next.size && String(result.cut.crop) === String(done.crop);
      const at = same && place ? place : await backend.suggestPlace(spelled.character, spelled.pose, next.size);
      if (result) {
        const way = following(result.cut, done);
        history.rewrite((old) => ({
          ...old,
          place: same ? old.place : at,
          items: way.items(old.items),
          tip: way.tip(old.tip),
        }));
        items.follow(way);
      } else history.opened(false);
      setPlace(at);
      setResult({ cut: done, size: next.size, retouched });
      const soft = done.how === "sharp" || done.how === "plain" ? "" : `\n\n${t(`add.${done.how}`)}`;
      setMessage({ kind: "info", text: t(whole ? "add.checkClear" : "add.check") + soft });
    });
  };

  /** The program may be wrong about it. Lines that were drawn by hand stay. */
  const setClear = async (next: boolean) => {
    if (!source || next === clear) return;
    let cutAgain = {};
    const known = await run(t("add.opening"), async () => {
      const info = await backend.setTransparent(next);
      cutAgain = { size: info.size, limit: info.limit, clear: next };
      setSource({ ...source, info });
      setSize(info.size);
      setLimit(info.limit);
      setSharpen(info.small);
      setMessage({ kind: info.background === "busy" ? "problem" : "info", text: t(`background.${info.background}`) });
    });
    // Without a new cutout the old one must not be added
    if (known && result && !(await cut(cutAgain))) drop();
  };

  const start = () => {
    const key = [spelled.character, spelled.pose, spelled.version].map(slug).join("/");
    const problem = !complete
      ? "namesMissing"
      : versions.some((v) => v.key === key)
        ? "versionExists"
        : null;
    if (problem) {
      setMessage({ kind: "problem", text: t(`problems.${problem}`, { detail: spelled.version }) });
    } else void cut();
  };

  const add = async () => {
    if (!place) return;
    let key: string | null = null;
    await run(t("add.adding"), async () => {
      key = await backend.addVersion(spelled, items.tip, items.items, items.smoke, brush.strokes, place);
      drop();
      setSource(null);
      setNames({ ...spelled, pose: "", version: "Original" });
      setMessage({ kind: "done", text: t("add.added", { name: autoLabel(spelled) }) });
      await reload();
    });
    if (key) onAdded(key);
  };

  const cleaning = result !== null && mode === "clean";
  const adding = result !== null && mode === "items";
  const smoke = overview?.smoke ? items.wisp(place?.scale) : null;
  const before = useOriginal(result?.retouched);
  const color = checkColor ? CHECK_COLOR : cssColor(overview?.background ?? [21, 33, 31]);
  const similar = versions.filter((v) => slug(v.character) === slug(names.character));
  const unique = (list: string[]) => [...new Set(list)];
  const poses = unique(similar.map((v) => v.pose));
  const known = new Set(poses.map(slug));
  const otherPoses = unique(versions.map((v) => v.pose)).filter((pose) => !known.has(slug(pose)));
  const versionsKnown = versionNames(names, versions);

  return (
    <div ref={page} className="flex h-full">
      <section className="flex min-w-0 flex-1 flex-col">
        <div className="flex min-h-12 shrink-0 flex-wrap items-center gap-x-3 gap-y-1.5 border-b px-3 py-1.5 text-sm">
          {result && (
            <ToggleGroup
              variant="outline"
              size="sm"
              spacing={0}
              value={[mode]}
              onValueChange={([next]) => {
                if (!next) return;
                setMode(next as typeof mode);
                setCheckColor(next === "clean");
              }}
            >
              <ToggleGroupItem value="place">{t("tools.place")}</ToggleGroupItem>
              <ToggleGroupItem value="clean">{t("tools.clean")}</ToggleGroupItem>
              {items.there && (
                <ToggleGroupItem value="items">{t("tools.items")}</ToggleGroupItem>
              )}
            </ToggleGroup>
          )}
          {result && <UndoButton disabled={busy || !history.canUndo} onUndo={undo} />}
          {cleaning && <BrushTools brush={brush} />}
          {(cleaning || adding || (!result && source)) && <ZoomTools view={view} hint={!cleaning} />}
        </div>
        <div className="relative min-h-0 flex-1 bg-neutral-800">
          {!source && !busy && (
            <div className="absolute inset-0 flex flex-col items-center justify-center gap-3 p-8 text-center text-neutral-300">
              <p className="max-w-md text-sm">{t("add.empty")}</p>
              <Button variant="secondary" onClick={() => backend.showFolder(null).catch(fail)}>
                <FolderOpen /> {t("add.openInbox")}
              </Button>
            </div>
          )}
          {source && !result && (
            <PictureView
              key="source"
              ref={view}
              image={source.image}
              width={source.info.width}
              height={source.info.height}
              background={CHECK_COLOR}
            />
          )}
          {result && !cleaning && !adding && (
            <ScreenPreview
              image={result.retouched.canvas}
              width={result.cut.width}
              height={result.cut.height}
              center={result.cut.center}
              place={place}
              items={items.items}
              smoke={smoke}
              background={color}
              onPlace={(p) => !busy && setPlace(p)}
            />
          )}
          {result && (cleaning || adding) && (
            <PictureView
              key="clean"
              ref={view}
              image={result.retouched.canvas}
              width={result.cut.width}
              height={result.cut.height}
              background={color}
              smoke={smoke}
              {...(cleaning
                ? { ...brush.drawing, items: items.items, before }
                : items.drawing(result.cut.width, result.cut.height, busy))}
            />
          )}
        </div>
      </section>

      <aside className="flex w-96 shrink-0 flex-col border-l">
        <div className="min-h-0 flex-1 space-y-5 overflow-y-auto p-4">
          <Step number={1} title={t("add.stepPicture")}>
            <div className="flex gap-2">
              <Select
                value={current ?? null}
                disabled={busy || result !== null || inbox.length === 0}
                onValueChange={(name) => name && name !== current && void load(name)}
              >
                <SelectTrigger className="min-w-0 flex-1" aria-label={t("add.stepPicture")}>
                  <SelectValue className="truncate">{(name) => name ?? t("add.noPicture")}</SelectValue>
                </SelectTrigger>
                <SelectContent>
                  {inbox.map((name) => (
                    <SelectItem key={name} value={name}>
                      {name}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
              <Button variant="outline" disabled={busy || result !== null} onClick={() => void browse()}>
                {t("add.otherFile")}
              </Button>
            </div>
          </Step>

          <Step number={2} title={t("add.stepNames")} info={t("add.namesHint")}>
            <div className="space-y-1.5">
              <NameField
                label={t("add.character")}
                value={names.character}
                known={unique(versions.map((v) => v.character))}
                onChange={(character) => setNames((n) => ({ ...n, character }))}
              />
              <NameField
                label={t("add.pose")}
                value={names.pose}
                // A new character has no poses yet, so those of the others are listed right away
                known={poses.length ? poses : otherPoses}
                more={poses.length ? { label: t("add.otherPoses"), names: otherPoses } : undefined}
                onChange={(pose) => setNames((n) => ({ ...n, pose }))}
              />
              <NameField
                label={t("add.version")}
                value={names.version}
                known={versionsKnown.known}
                more={{ label: t("add.otherVersions"), names: versionsKnown.others, on: true }}
                taken={versionsKnown.taken}
                onChange={(version) => setNames((n) => ({ ...n, version }))}
              />
            </div>
          </Step>

          <Step number={3} title={t("add.stepSize")} info={t("add.sizeHint")}>
            <div className="grid gap-1" role="radiogroup" aria-label={t("add.stepSize")}>
              {SIZES.map((s) => (
                <label key={s} className="flex items-center gap-2 text-sm">
                  <input
                    type="radio"
                    name="size"
                    className="size-4 accent-primary"
                    checked={size === s}
                    disabled={busy || !source}
                    onChange={() => {
                      setSize(s);
                      if (result) void cut({ size: s });
                    }}
                  />
                  {t(`size.${s}`)}
                </label>
              ))}
            </div>
            {clear && !result && (
              <label className="flex items-start gap-2 pt-1 text-sm">
                <Checkbox
                  className="mt-0.5"
                  checked={sharpen}
                  disabled={busy}
                  onCheckedChange={(on) => setSharpen(on === true)}
                />
                <span>
                  {t("add.sharpen")}
                  <span className="block text-xs text-muted-foreground">
                    {t(source?.info.small ? "add.sharpenSmall" : "add.sharpenLarge")}
                  </span>
                </span>
              </label>
            )}
          </Step>

          {result && (
            <Step number={4} title={t("add.stepCheck")} info={t("place.hint")}>
              <PlaceButtons
                place={busy ? null : place}
                picture={result.cut}
                onPlace={setPlace}
                onReset={() =>
                  backend.suggestPlace(spelled.character, spelled.pose, size).then(setPlace, fail)
                }
              />
              {source && (
                <BackgroundTools
                  background={source.info.background}
                  checkColor={checkColor}
                  onCheckColor={setCheckColor}
                  limit={limit}
                  shadow={shadow}
                  disabled={busy}
                  onLimit={setLimit}
                  onCut={(change) => {
                    if (change.shadow !== undefined) setShadow(change.shadow);
                    void cut(change);
                  }}
                />
              )}
            </Step>
          )}
          {result && (
            <section className="space-y-2">
              <h2 className="text-sm text-muted-foreground">{t("add.items")}</h2>
              <CigaretteCard
                items={items}
                picture={result.cut}
                smoke={overview?.smoke ?? false}
                moving={adding}
                disabled={busy}
                onMove={(moving) => {
                  setMode(moving ? "items" : adding ? "place" : mode);
                  if (!moving) return;
                  setCheckColor(false);
                  const area = closeUp(items.items[0], result.cut);
                  // After the picture is there
                  requestAnimationFrame(() => requestAnimationFrame(() => view.current?.show(...area)));
                }}
              />
            </section>
          )}
        </div>

        <div className="space-y-3 border-t p-4">
          <Message message={message} />
          <enlarger.Hint />
          {source && (
            <div className="flex items-center gap-2 text-sm">
              <span className="flex items-center gap-1">
                {t("add.transparent")}
                <Info text={t("add.transparentHint")} />
              </span>
              <ToggleGroup
                variant="outline"
                size="sm"
                spacing={0}
                className="ml-auto"
                aria-label={t("add.transparent")}
                value={[clear ? "yes" : "no"]}
                disabled={busy}
                onValueChange={([next]) => next && void setClear(next === "yes")}
              >
                <ToggleGroupItem value="yes">{t("add.isTransparent")}</ToggleGroupItem>
                <ToggleGroupItem value="no">{t("add.notTransparent")}</ToggleGroupItem>
              </ToggleGroup>
            </div>
          )}
          {result ? (
            <div className="flex gap-2">
              <Button
                variant="outline"
                size="lg"
                disabled={busy}
                onClick={() => {
                  drop();
                  setMessage(null);
                }}
              >
                {t("add.back")}
              </Button>
              <Button size="lg" className="flex-1" disabled={busy || !place} onClick={() => void add()}>
                {t("add.accept")}
              </Button>
            </div>
          ) : (
            <Button size="lg" className="w-full" disabled={busy || !source} onClick={start}>
              {t(clear ? "add.continue" : "add.cut")}
            </Button>
          )}
        </div>
      </aside>
    </div>
  );
}

interface StepProps {
  number: number;
  title: string;
  info?: string;
  children: ReactNode;
}

function Step({ number, title, info, children }: StepProps) {
  return (
    <section className="space-y-2">
      <h2 className="flex items-center gap-2 text-sm font-medium">
        <span className="flex size-5 items-center justify-center rounded-full bg-primary text-xs text-primary-foreground">
          {number}
        </span>
        {title}
        {info && <Info text={info} />}
      </h2>
      {children}
    </section>
  );
}
