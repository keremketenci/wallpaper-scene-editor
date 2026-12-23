import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen } from "lucide-react";
import { useTranslation } from "react-i18next";
import { EnlargerHint } from "@/components/Enlarger";
import { Message, type MessageContent } from "@/components/Message";
import { NameField } from "@/components/NameField";
import { BackgroundTools, BrushTools, useBrush, ZoomTools } from "@/components/PictureTools";
import { PictureView, type PictureViewHandle } from "@/components/PictureView";
import { PlaceButtons } from "@/components/PlaceButtons";
import { ScreenPreview } from "@/components/ScreenPreview";
import {
  backend,
  loadImage,
  pictureUrl,
  problemText,
  type Cut,
  type Names,
  type Picture,
  type Place,
  type Point,
  type Size,
} from "@/lib/backend";
import { autoLabel, knownSpelling, slug } from "@/lib/names";
import { Retouched } from "@/lib/retouch";
import { cssColor } from "@/lib/color";
import { CHECK_COLOR } from "@/lib/screen";
import { useProject } from "@/project/ProjectContext";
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

export function AddPicture({ onAdded }: { onAdded: (key: string) => void }) {
  const { t } = useTranslation();
  const { overview, reload, guard } = useProject();
  const [source, setSource] = useState<Source | null>(null);
  const [names, setNames] = useState<Names>(NO_NAMES);
  const [tip, setTip] = useState<Point | null>(null);
  const [noCigarette, setNoCigarette] = useState(false);
  const [size, setSize] = useState<Size>("full");
  const [limit, setLimit] = useState(60);
  const [shadow, setShadow] = useState(true);
  const [result, setResult] = useState<Result | null>(null);
  const [place, setPlace] = useState<Place | null>(null);
  const [mode, setMode] = useState<"place" | "clean">("place");
  const [checkColor, setCheckColor] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<MessageContent | null>(null);
  const view = useRef<PictureViewHandle>(null);
  const page = useRef<HTMLDivElement>(null);
  const brush = useBrush(result, busy, view, page);
  const revision = useRef(0);

  const versions = overview?.versions ?? [];
  const inbox = overview?.inbox ?? [];
  // Without smoke in the scene nobody has to be asked about the cigarette
  const smoke = overview?.smoke ?? true;
  const withoutTip = noCigarette || !smoke;
  const spelled = knownSpelling(names, versions);
  const complete = [spelled.character, spelled.pose, spelled.version].every((n) => slug(n) !== "");
  const usable = source !== null && source.info.background !== "busy";
  guard.current.busy = busy;
  guard.current.adding = result !== null;

  const fail = useCallback(
    (e: unknown) => setMessage({ kind: "problem", text: problemText(e, t) }),
    [t],
  );

  /** Runs one slow step; everything else is locked meanwhile. */
  const run = async (text: string, work: () => Promise<void>) => {
    setBusy(true);
    guard.current.busy = true;
    setMessage({ kind: "busy", text });
    try {
      await work();
    } catch (e) {
      fail(e);
    }
    guard.current.busy = false;
    setBusy(false);
  };

  const drop = () => {
    setResult(null);
    setPlace(null);
    brush.clear();
    setMode("place");
    setCheckColor(false);
  };

  const load = async (name: string, note?: MessageContent) => {
    drop();
    setTip(null);
    setNoCigarette(false);
    setShadow(true);
    await run(t("add.opening"), async () => {
      setSource(null);
      const info = await backend.openPicture(name);
      const image = await loadImage(pictureUrl("source", ++revision.current));
      setSource({ name, info, image });
      setSize(info.size);
      setLimit(info.limit);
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
    if (guard.current.busy) return;
    let last: string | null = null;
    let problem: unknown = null;
    for (const path of paths) {
      try {
        last = await backend.importPicture(path);
      } catch (e) {
        problem = e;
      }
    }
    if (last) {
      opening.current = true;
      await reload();
      await load(last);
      opening.current = false;
    }
    if (problem) fail(problem);
  };
  const importLatest = useRef(importFiles);
  importLatest.current = importFiles;
  useEffect(() => {
    const unlisten = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === "drop") void importLatest.current(payload.paths);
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

  const cut = async (change: { size?: Size; limit?: number; shadow?: boolean } = {}) => {
    const next = { size, limit, shadow, ...change };
    await run(t(result ? "add.cuttingAgain" : "add.cutting"), async () => {
      const done = await backend.cut(next.size, next.limit, next.shadow);
      const n = ++revision.current;
      const [cutout, plain] = await Promise.all([
        loadImage(pictureUrl("cutout", n)),
        loadImage(pictureUrl("plain", n)),
      ]);
      // Nothing exists behind a picture that was already transparent
      const original = source?.info.background === "clear" ? cutout : plain;
      const retouched = new Retouched(done, cutout, original);
      retouched.redraw(brush.strokes);
      // Keep the place chosen by hand as long as the same part of the picture is used
      const same = result?.size === next.size && String(result.cut.crop) === String(done.crop);
      if (!same || !place) {
        setPlace(await backend.suggestPlace(spelled.character, spelled.pose, next.size));
      }
      setResult({ cut: done, size: next.size, retouched });
      const soft = done.how === "sharp" ? "" : `\n\n${t(`add.${done.how}`)}`;
      setMessage({ kind: "info", text: t("add.check") + soft });
    });
  };

  const start = () => {
    const key = [spelled.character, spelled.pose, spelled.version].map(slug).join("/");
    const problem = !complete
      ? "namesMissing"
      : versions.some((v) => v.key === key)
        ? "versionExists"
        : !tip && !withoutTip
          ? "tipMissing"
          : null;
    if (problem) {
      setMessage({ kind: "problem", text: t(`problems.${problem}`, { detail: spelled.version }) });
    } else void cut();
  };

  const add = async () => {
    if (!place) return;
    let key: string | null = null;
    await run(t("add.adding"), async () => {
      key = await backend.addVersion(spelled, withoutTip ? null : tip, brush.strokes, place);
      drop();
      setSource(null);
      setNames({ ...spelled, pose: "", version: "Original" });
      setMessage({ kind: "done", text: t("add.added", { name: autoLabel(spelled) }) });
      await reload();
    });
    if (key) onAdded(key);
  };

  const cleaning = result !== null && mode === "clean";
  const color = checkColor ? CHECK_COLOR : cssColor(overview?.background ?? [21, 33, 31]);
  const similar = versions.filter((v) => slug(v.character) === slug(names.character));
  const unique = (list: string[]) => [...new Set(list)];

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
                if (next === "clean") setCheckColor(true);
              }}
            >
              <ToggleGroupItem value="place">{t("tools.place")}</ToggleGroupItem>
              <ToggleGroupItem value="clean">{t("tools.clean")}</ToggleGroupItem>
            </ToggleGroup>
          )}
          {cleaning && <BrushTools brush={brush} />}
          {(cleaning || (!result && source)) && <ZoomTools view={view} hint={!cleaning} />}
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
              marker={tip && !withoutTip ? tip : null}
              onPress={([x, y]) => {
                if (busy || !smoke || x < 0 || y < 0 || x >= source.info.width || y >= source.info.height) return;
                setTip([x, y]);
                setNoCigarette(false);
              }}
            />
          )}
          {result && !cleaning && (
            <ScreenPreview
              image={result.retouched.canvas}
              width={result.cut.width}
              height={result.cut.height}
              center={result.cut.center}
              place={place}
              background={color}
              onPlace={(p) => !busy && setPlace(p)}
            />
          )}
          {cleaning && (
            <PictureView
              key="clean"
              ref={view}
              image={result.retouched.canvas}
              width={result.cut.width}
              height={result.cut.height}
              background={color}
              {...brush.drawing}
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

          <Step number={2} title={t("add.stepNames")}>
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
                known={unique(similar.map((v) => v.pose))}
                onChange={(pose) => setNames((n) => ({ ...n, pose }))}
              />
              <NameField
                label={t("add.version")}
                value={names.version}
                known={["Original", "Mouth closed"]}
                onChange={(version) => setNames((n) => ({ ...n, version }))}
              />
            </div>
            <p className="text-xs text-muted-foreground">
              {complete ? t("add.nameInList", { name: autoLabel(spelled) }) : t("add.namesHint")}
            </p>
          </Step>

          {smoke && (
            <Step number={3} title={t("add.stepCigarette")}>
              <p className="text-xs text-muted-foreground">{t("add.cigaretteHint")}</p>
              <label className="flex items-center gap-2 text-sm">
                <Checkbox
                  checked={noCigarette}
                  disabled={busy || result !== null}
                  onCheckedChange={(checked) => setNoCigarette(checked)}
                />
                {t("add.noCigarette")}
              </label>
            </Step>
          )}

          <Step number={smoke ? 4 : 3} title={t("add.stepSize")}>
            <div className="grid gap-1" role="radiogroup" aria-label={t("add.stepSize")}>
              {SIZES.map((s) => (
                <label key={s} className="flex items-center gap-2 text-sm">
                  <input
                    type="radio"
                    name="size"
                    className="size-4 accent-primary"
                    checked={size === s}
                    disabled={busy || !usable}
                    onChange={() => {
                      setSize(s);
                      if (result) void cut({ size: s });
                    }}
                  />
                  {t(`size.${s}`)}
                </label>
              ))}
            </div>
          </Step>

          {result && (
            <Step number={smoke ? 5 : 4} title={t("add.stepCheck")}>
              <PlaceButtons
                place={busy ? null : place}
                width={result.cut.width}
                center={result.cut.center}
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
        </div>

        <div className="space-y-3 border-t p-4">
          <Message message={message} />
          <EnlargerHint />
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
            <Button size="lg" className="w-full" disabled={busy || !usable} onClick={start}>
              {t("add.cut")}
            </Button>
          )}
        </div>
      </aside>
    </div>
  );
}

function Step({ number, title, children }: { number: number; title: string; children: ReactNode }) {
  return (
    <section className="space-y-2">
      <h2 className="flex items-center gap-2 text-sm font-medium">
        <span className="flex size-5 items-center justify-center rounded-full bg-primary text-xs text-primary-foreground">
          {number}
        </span>
        {title}
      </h2>
      {children}
    </section>
  );
}
