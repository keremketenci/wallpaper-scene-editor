import { useCallback, useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { ClipboardCopy, FolderOpen, Undo2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { BrushSize } from "@/components/BrushSize";
import { ColorField } from "@/components/ColorField";
import { enlarger } from "@/components/Enlarger";
import { Info } from "@/components/Info";
import { Message, type MessageContent } from "@/components/Message";
import { PictureView, type PictureViewHandle } from "@/components/PictureView";
import { ZoomTools } from "@/components/PictureTools";
import { Choice, CHOSEN, Swapped } from "@/lib/accessories";
import {
  backend,
  loadImage,
  pictureUrl,
  problemText,
  type Color,
  type How,
  type Point,
  type Second,
  type Version,
} from "@/lib/backend";
import { isTyping, resized, usable, useBrushKeys } from "@/lib/brush";
import { LONGEST_NAME } from "@/lib/names";
import { VIEWS, type View } from "@/lib/settings";
import { useSettings } from "@/settings/SettingsContext";
import { Button } from "@/shadcn/ui/button";
import { Checkbox } from "@/shadcn/ui/checkbox";
import { Input } from "@/shadcn/ui/input";
import { ToggleGroup, ToggleGroupItem } from "@/shadcn/ui/toggle-group";

interface AddAccessoryProps {
  version: Version;
  /** The others of its pose. */
  others: Version[];
  folder?: string;
  background: string;
  busy: boolean;
  onBusy: (busy: boolean) => void;
  /** Something was chosen that would be lost. */
  onChanged: (changed: boolean) => void;
  onDone: () => void;
  onCancel: () => void;
}

interface Pictures {
  picture: HTMLImageElement;
  other: HTMLImageElement;
  choice: Choice;
  result: Swapped;
  /** Only the picture of the version itself. */
  alone: boolean;
}

/** Since the last change the real result is made this much later, in milliseconds. */
const PAUSE = 200;

/** "arm": shows which way an arm goes. */
type Tool = "pick" | "paint" | "erase" | "arm";

/** To see at a glance what gets another color. */
const TEST: Color = [40, 130, 230];

/** Cuts something out that a character wears, by comparing two pictures of it, or finds what gets another color. */
export function AddAccessory(props: AddAccessoryProps) {
  const { version, others, folder, background, busy, onBusy, onChanged, onDone, onCancel } = props;
  const { t } = useTranslation();
  const { settings, updateSettings } = useSettings();
  const [pictures, setPictures] = useState<Pictures | null>(null);
  const [message, setMessage] = useState<MessageContent | null>(null);
  const [needsEnlarger, setNeedsEnlarger] = useState(false);
  /** Which one is painted on, and shown as the original. */
  const [base, setBase] = useState<"picture" | "other">("picture");
  const [tool, setTool] = useState<Tool>("pick");
  const [differing, setDiffering] = useState(true);
  const [radius, setRadius] = useState(18);
  const [zoom, setZoom] = useState(1);
  /** The version itself has it, not the second picture. */
  const [drawn, setDrawn] = useState<boolean | null>(null);
  const [name, setName] = useState("");
  const [on, setOn] = useState(true);
  const [removable, setRemovable] = useState(true);
  const [colored, setColored] = useState(false);
  const [gold, setGold] = useState(true);
  const [test, setTest] = useState<Color>(TEST);
  /** In that color, if the result shows the picture without it. */
  const [tinted, setTinted] = useState<HTMLImageElement | null>(null);
  const [ways, setWays] = useState<How["ways"]>([]);
  /** The line that is being drawn along an arm. */
  const way = useRef<[Point, Point] | null>(null);
  const [chosen, setChosen] = useState(false);
  /** Nothing can be saved: what was chosen has no result. */
  const [failed, setFailed] = useState(false);
  const [versionOfChoice, setVersionOfChoice] = useState(0);
  const page = useRef<HTMLDivElement>(null);
  const view = useRef<PictureViewHandle>(null);
  const line = useRef<Point[] | null>(null);
  const revision = useRef(0);

  /** Counts the changes, so that a result that is not the newest one is not shown. */
  const changes = useRef(0);
  const making = useRef<Promise<unknown>>(Promise.resolve());

  const views = settings.accessoryViews;
  const painting = pictures !== null && (tool === "paint" || tool === "erase");
  /** There is no picture of the arm without its bracelets, so the program draws one. */
  const redrawn = pictures !== null && pictures.alone && colored && removable;
  /** The result is the picture without it. */
  const off = drawn === true && removable;
  const onBrushSize = (larger: boolean) => setRadius((r) => resized(r, larger, zoom));
  useBrushKeys(page, painting ? { onSize: onBrushSize, onErase: (erase) => setTool(erase ? "erase" : "paint") } : null);

  const fail = useCallback((e: unknown) => setMessage({ kind: "problem", text: problemText(e, t) }), [t]);
  const work = async (text: string, action: () => Promise<void>) => {
    onBusy(true);
    setMessage({ kind: "busy", text });
    try {
      await action();
    } catch (e) {
      fail(e);
    }
    onBusy(false);
  };
  useEffect(() => () => void backend.closeComparison().catch(() => {}), []);

  /** `paint`: something gets another color, instead of being taken off. */
  const compare = (second: Second, paint = false) =>
    work(t("accessories.comparing"), async () => {
      setPictures(null);
      setTinted(null);
      setWays([]);
      setColored(paint);
      setRemovable(!paint);
      setGold(true);
      changes.current++;
      setNeedsEnlarger(false);
      setChosen(false);
      onChanged(false);
      const alone = second === "none";
      const { width, height, sharp } = await backend.comparePictures(version.key, second);
      const n = ++revision.current;
      const [picture, other, parts] = await Promise.all(
        ["picture", "other", "parts"].map((what) => loadImage(pictureUrl(`compare/${what}`, n), true)),
      );
      const choice = new Choice(parts, width, height);
      const differs = choice.differs;
      setPictures({ picture, other, choice, result: new Swapped(picture, other, choice), alone });
      setBase("picture");
      setTool(differs ? "pick" : "paint");
      setDiffering(differs);
      setDrawn(alone || typeof second === "object" && "file" in second ? true : null);
      setNeedsEnlarger(!sharp);
      const next = paint ? "accessories.paintGold" : alone ? "accessories.paintIt" : differs ? "accessories.pickIt" : "accessories.nothingDiffers";
      setMessage({ kind: "info", text: t(next) });
    });

  const browse = async () => {
    const file = await open({
      defaultPath: folder,
      filters: [{ name: t("add.pictures"), extensions: ["png", "jpg", "jpeg", "webp"] }],
    });
    if (file) await compare({ file });
  };

  /** Something else is chosen now. "whole": not only painted, which shows on the result already. */
  const touched = (whole: boolean) => {
    const some = !pictures!.choice.empty;
    if (whole) pictures!.result.update();
    setChosen(some);
    setVersionOfChoice(++changes.current);
    onChanged(some);
    view.current?.redraw();
  };
  const undo = () => {
    if (busy || line.current || way.current) return;
    if (tool === "arm" && ways.length) {
      setWays(ways.slice(0, -1));
      return;
    }
    if (!pictures?.choice.canUndo) return;
    pictures.choice.undo();
    touched(true);
  };
  const undoing = useRef(undo);
  undoing.current = undo;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.key.toLowerCase() !== "z" || isTyping(e) || !page.current?.getClientRects().length) return;
      e.preventDefault();
      undoing.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  /** Cuts out what is chosen now. One after the other: the backend keeps the last one, which is what gets saved. */
  const cut = (has: boolean) => {
    const how = { drawn: has, removable, colored, gold, ways: redrawn ? ways : [] };
    const next = making.current
      .catch(() => {})
      .then(async () => backend.tryAccessory(await pictures!.choice.file(), how, test));
    making.current = next;
    return next;
  };
  // The real result follows when the brush rests
  useEffect(() => {
    if (!pictures || !chosen || drawn === null || busy) return;
    let old = false;
    const timer = setTimeout(async () => {
      const now = changes.current;
      try {
        await cut(drawn);
        if (old) return;
        const n = ++revision.current;
        const [image, other] = await Promise.all([
          loadImage(pictureUrl(`compare/${off ? "without" : "with"}`, n), true),
          off && colored ? loadImage(pictureUrl("compare/with", n)) : null,
        ]);
        if (old || line.current || now !== changes.current) return;
        pictures.result.finish(image);
        setTinted(other);
        setFailed(false);
        setMessage((m) => (m?.kind === "problem" ? null : m));
        view.current?.redraw();
      } catch (e) {
        if (old || line.current || now !== changes.current) return;
        // Such as no gold: the picture as it is
        setFailed(true);
        setTinted(null);
        pictures.result.finish(pictures.picture);
        view.current?.redraw();
        fail(e);
      }
    }, PAUSE);
    return () => {
      old = true;
      clearTimeout(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pictures, chosen, drawn, versionOfChoice, busy, removable, colored, gold, test, ways]);

  const save = () =>
    work(t("characters.saving"), async () => {
      await cut(drawn!);
      await backend.addAccessory(name.trim(), on);
      onChanged(false);
      onDone();
    });

  const lineRadius = usable(radius, zoom) / zoom;
  const image = pictures && (base === "other" ? pictures.other : pictures.picture);
  const panes = (pictures && image ? views : []).map((which) => ({
    image: which === "result" ? pictures!.result.canvas : image!,
    name: t(
      which !== "result" || drawn === null
        ? `accessories.view.${which}`
        : `accessories.${off ? "without" : colored ? "recolored" : "with"}`,
    ),
    bare: which !== "painting",
  }));
  if (tinted && views.includes("result")) panes.push({ image: tinted, name: t("accessories.recolored"), bare: true });
  /** The result follows the brush. */
  const paint = (points: Point[]) => {
    const area = pictures!.choice.draw(points, lineRadius, tool === "erase", differing);
    if (area) pictures!.result.update(area);
    view.current?.redraw();
  };
  const ready = chosen && drawn !== null && !failed;
  const arms = tool === "arm" && redrawn;
  return (
    <div ref={page} className="flex h-full min-w-0 flex-1">
      <section className="flex min-w-0 flex-1 flex-col">
        {pictures && (
          <div className="flex min-h-12 shrink-0 flex-wrap items-center gap-x-3 gap-y-1.5 border-b px-3 py-1.5 text-sm">
            <div className="flex items-center gap-2" title={t("accessories.viewHint")}>
              {t("accessories.show")}
              <ToggleGroup
                multiple
                variant="outline"
                size="sm"
                spacing={0}
                value={views}
                onValueChange={(next) => {
                  // The last one stays, and they keep their order
                  if (next.length) updateSettings({ accessoryViews: VIEWS.filter((which) => next.includes(which)) });
                }}
              >
                {VIEWS.map((which: View) => (
                  <ToggleGroupItem key={which} value={which}>{t(`accessories.view.${which}`)}</ToggleGroupItem>
                ))}
              </ToggleGroup>
            </div>
            {!pictures.alone && (
              <ToggleGroup
                variant="outline"
                size="sm"
                spacing={0}
                value={[base]}
                title={t("accessories.baseHint")}
                onValueChange={([next]) => next && setBase(next as typeof base)}
              >
                <ToggleGroupItem value="picture">{t("accessories.thisPicture")}</ToggleGroupItem>
                <ToggleGroupItem value="other">{t("accessories.secondPicture")}</ToggleGroupItem>
              </ToggleGroup>
            )}
            <ToggleGroup
              variant="outline"
              size="sm"
              spacing={0}
              value={[tool]}
              onValueChange={([next]) => next && setTool(next as Tool)}
            >
              {pictures.choice.differs && (
                <ToggleGroupItem value="pick" title={t("accessories.pickHint")}>{t("accessories.pick")}</ToggleGroupItem>
              )}
              <ToggleGroupItem value="paint">{t("motion.paint")}</ToggleGroupItem>
              <ToggleGroupItem value="erase">{t("tools.erase")}</ToggleGroupItem>
              {redrawn && (
                <ToggleGroupItem value="arm" title={t("accessories.armHint")}>{t("accessories.arm")}</ToggleGroupItem>
              )}
            </ToggleGroup>
            {painting && <BrushSize radius={radius} onRadius={setRadius} zoom={zoom} hint={t("motion.brushHint")} />}
            {painting && pictures.choice.differs && (
              <label
                className={`flex items-center gap-2 ${tool === "erase" ? "opacity-50" : ""}`}
                title={t("accessories.differingHint")}
              >
                <Checkbox checked={differing} disabled={tool === "erase"} onCheckedChange={(next) => setDiffering(next)} />
                {t("accessories.differing")}
              </label>
            )}
            <Button variant="outline" size="sm" disabled={busy || !(arms && ways.length) && !pictures.choice.canUndo} onClick={undo}>
              <Undo2 /> {t("tools.undo")}
            </Button>
            <ZoomTools view={view} hint={false} />
          </div>
        )}
        <div className="relative min-h-0 flex-1 bg-neutral-800">
          {pictures ? (
            <PictureView
              ref={view}
              image={image}
              panes={panes}
              width={pictures.choice.width}
              height={pictures.choice.height}
              background={background}
              brush={painting ? { radius: usable(radius, zoom), erase: tool === "erase", color: CHOSEN } : undefined}
              onBrushSize={onBrushSize}
              onZoom={setZoom}
              overlay={(context, place) => {
                const [x, y] = place([0, 0]);
                const [right, bottom] = place([pictures.choice.width, pictures.choice.height]);
                const { found, chosen: marked } = pictures.choice;
                for (const [layer, strength] of [[found, 0.3], [marked, 0.6]] as const) {
                  context.globalAlpha = strength;
                  context.drawImage(layer, x, y, right - x, bottom - y);
                }
                context.globalAlpha = 1;
                if (!redrawn) return;
                context.strokeStyle = context.fillStyle = "#38bdf8";
                context.lineWidth = 3;
                for (const line of way.current ? [...ways, way.current] : ways) {
                  const [from, to] = line.map(place);
                  context.beginPath();
                  context.moveTo(...from);
                  context.lineTo(...to);
                  context.stroke();
                  for (const end of [from, to]) {
                    context.beginPath();
                    context.arc(...end, 5, 0, 2 * Math.PI);
                    context.fill();
                  }
                }
              }}
              onPress={(point, now) => {
                if (busy) return;
                const { choice } = pictures;
                if (tool === "arm") {
                  if (arms) way.current = [point, point];
                  return;
                }
                if (tool === "pick") {
                  const part = choice.partAt(point, 10 / now);
                  if (!part) return;
                  choice.remember();
                  choice.toggle(part);
                  touched(true);
                  return;
                }
                choice.remember();
                line.current = [point];
                paint([point]);
              }}
              onDrag={(point) => {
                if (way.current) {
                  way.current = [way.current[0], point];
                  view.current?.redraw();
                }
                if (!line.current) return;
                line.current.push(point);
                paint(line.current.slice(-2));
              }}
              onRelease={() => {
                const done = way.current;
                way.current = null;
                // A click is no direction
                if (done && Math.hypot(done[1][0] - done[0][0], done[1][1] - done[0][1]) > 8) setWays([...ways, done]);
                if (!line.current) return;
                line.current = null;
                touched(false);
              }}
            />
          ) : (
            <p className="absolute inset-x-8 top-1/3 text-center text-sm text-neutral-300">{t("accessories.start")}</p>
          )}
        </div>
      </section>

      <aside className="flex w-80 shrink-0 flex-col gap-5 overflow-y-auto border-l p-4">
        <section className="space-y-2">
          <h2 className="flex items-center gap-1 text-sm font-medium">
            {t("accessories.second")}
            <Info text={t("accessories.secondHint")} />
          </h2>
          <Button variant="outline" className="w-full" disabled={busy} onClick={() => void browse()}>
            <FolderOpen /> {t("accessories.browse")}
          </Button>
          {others.map((other) => (
            <Button
              key={other.key}
              variant="outline"
              className="w-full justify-start gap-2"
              disabled={busy}
              onClick={() => void compare({ version: other.key })}
            >
              <img src={pictureUrl(`small/${other.key}`)} alt="" className="max-h-6 max-w-6" />
              <span className="truncate">{other.version}</span>
            </Button>
          ))}
          <Button variant="outline" className="w-full" disabled={busy} onClick={() => void compare("none")}>
            {t("accessories.alone")}
          </Button>
          <div className="flex items-center gap-1">
            <Button variant="outline" className="min-w-0 flex-1" disabled={busy} onClick={() => void compare("none", true)}>
              {t("accessories.paintOnly")}
            </Button>
            <Info text={t("accessories.paintOnlyHint")} />
          </div>
          <Button
            variant="ghost"
            size="sm"
            className="w-full"
            title={t("accessories.prompt")}
            onClick={() =>
              void navigator.clipboard
                .writeText(t("accessories.prompt"))
                .then(() => setMessage({ kind: "done", text: t("accessories.copied") }), fail)
            }
          >
            <ClipboardCopy /> {t("accessories.copy")}
          </Button>
        </section>
        {pictures && (
          <>
            {!pictures.alone && (
              <section className="space-y-2">
                <h2 className="flex items-center gap-1 text-sm font-medium">
                  {t("accessories.which")}
                  <Info text={t("accessories.whichHint")} />
                </h2>
                <ToggleGroup
                  variant="outline"
                  spacing={0}
                  className="w-full"
                  value={drawn === null ? [] : [drawn ? "own" : "other"]}
                  disabled={busy}
                  onValueChange={([next]) => {
                    if (!next) return;
                    setDrawn(next === "own");
                    if (next !== "own") setRemovable(true);
                    setOn(next === "own");
                    setBase(next === "own" ? "picture" : "other");
                  }}
                >
                  <ToggleGroupItem value="own" className="flex-1">{t("accessories.thisPicture")}</ToggleGroupItem>
                  <ToggleGroupItem value="other" className="flex-1">{t("accessories.secondPicture")}</ToggleGroupItem>
                </ToggleGroup>
              </section>
            )}
            <label className="space-y-2 text-sm font-medium">
              {t("accessories.name")}
              <Input
                className="mt-2 font-normal"
                value={name}
                maxLength={LONGEST_NAME}
                placeholder={t("accessories.example")}
                disabled={busy}
                onChange={(e) => setName(e.target.value)}
              />
            </label>
            <section className="space-y-2 text-sm">
              <h2 className="flex items-center gap-1 font-medium">
                {t("accessories.can")}
                <Info text={t("accessories.canHint")} />
              </h2>
              <label className="flex items-center gap-2">
                <Checkbox
                  checked={colored}
                  disabled={busy || !removable}
                  onCheckedChange={(next) => {
                    setColored(next);
                    if (tool === "arm") setTool("paint");
                  }}
                />
                {t("accessories.colored")}
              </label>
              {colored && (
                <label className="flex items-center gap-2 pl-6">
                  <Checkbox checked={gold} disabled={busy} onCheckedChange={(next) => setGold(next)} />
                  {t("accessories.gold")}
                  <Info text={t("accessories.goldHint")} />
                </label>
              )}
              <label className="flex items-center gap-2">
                <Checkbox
                  checked={removable}
                  disabled={busy || !colored || drawn !== true}
                  onCheckedChange={(next) => {
                    setRemovable(next);
                    if (!next) setOn(true);
                    if (tool === "arm") setTool("paint");
                  }}
                />
                {t("accessories.removable")}
              </label>
              {removable && (
                <label className="flex items-center gap-2 pl-6">
                  <Checkbox checked={on} disabled={busy} onCheckedChange={(next) => setOn(next)} />
                  {t("accessories.on")}
                </label>
              )}
            </section>
            {colored && (
              <section className="space-y-2">
                <h2 className="flex items-center gap-1 text-sm font-medium">
                  {t("accessories.test")}
                  <Info text={t("accessories.testHint")} />
                </h2>
                <ColorField color={test} disabled={busy} onColor={setTest} />
              </section>
            )}
            <Button size="lg" disabled={busy || !ready || !name.trim()} onClick={() => void save()}>
              {t("accessories.save")}
            </Button>
          </>
        )}
        <Message message={message} />
        {needsEnlarger && <enlarger.Hint />}
        <Button variant="outline" className="mt-auto" disabled={busy} onClick={onCancel}>
          {t("accessories.cancel")}
        </Button>
      </aside>
    </div>
  );
}
