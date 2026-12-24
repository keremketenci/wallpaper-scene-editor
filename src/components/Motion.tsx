import { useCallback, useEffect, useRef, useState } from "react";
import { Eye as EyeIcon, Pause, Play, Undo2, WandSparkles } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useConfirm } from "@/components/Confirm";
import { finder } from "@/components/Finder";
import { Message, type MessageContent } from "@/components/Message";
import { ZoomTools } from "@/components/PictureTools";
import { PictureView, type PictureViewHandle } from "@/components/PictureView";
import { VersionList } from "@/components/VersionList";
import {
  backend,
  loadImage,
  pictureUrl,
  problemText,
  type Motion as Movement,
  type MotionPart,
  type Point,
  type Unsure,
  type Version,
} from "@/lib/backend";
import { cssColor } from "@/lib/color";
import { guess, guessEye, guessHairTop, MovingPicture, Painted, pixelsOf, roomOf, type Line } from "@/lib/motion";
import { useBusy, useProject } from "@/project/ProjectContext";
import { Button } from "@/shadcn/ui/button";
import { Checkbox } from "@/shadcn/ui/checkbox";
import { Slider } from "@/shadcn/ui/slider";
import { Switch } from "@/shadcn/ui/switch";
import { ToggleGroup, ToggleGroupItem } from "@/shadcn/ui/toggle-group";

interface Selected {
  item: Version;
  image: HTMLImageElement;
  pixels: ImageData;
  painted: Painted;
  moving: MovingPicture;
  /** null: never set up. */
  saved: Movement | null;
}

type Mode = "body" | "eyes" | "hair";
type Showing = "points" | "moving" | "closed";

/** A point that can be dragged. */
interface Handle {
  name: string;
  at: Point;
  color: string;
  /** Where its name is written, from the point; to the right if missing. */
  side?: Point;
  move: (motion: Movement, to: Point) => Movement;
}

const single = (v: number | readonly number[]) => (typeof v === "number" ? v : v[0]);
/** How close to a point a click has to be, on the screen. */
const NEAR = 16;
const BODY = "#facc15";
const EYES = ["#4ade80", "#fb923c"];
const HAIR = "#22d3ee";

/** From the waist to the neck, and across. */
function chestAxis(motion: Movement): Point {
  const [x, y] = [motion.neck[0] - motion.waist[0], motion.neck[1] - motion.waist[1]];
  const length = Math.max(1, Math.hypot(x, y));
  return [-y / length, x / length];
}

function handlesOf(motion: Movement, mode: Mode, t: (key: string) => string): Handle[] {
  if (mode === "hair") {
    const { hair } = motion;
    if (!hair) return [];
    const move = (m: Movement, top: Point) => (m.hair ? { ...m, hair: { ...m.hair, top } } : m);
    return [{ name: t("motion.hairTop"), at: hair.top, color: HAIR, move }];
  }
  if (mode === "eyes") {
    return motion.eyes.flatMap((eye, i) => {
      const color = EYES[i];
      // Away from the eye, so that the names do not cover it
      const [a, b] = eye.corners;
      const [left, right]: Point[] = a[0] <= b[0] ? [[-1, 0], [1, 0]] : [[1, 0], [-1, 0]];
      const change = (part: (to: Point) => Partial<typeof eye>) => (m: Movement, to: Point) => ({
        ...m,
        eyes: m.eyes.map((e, k) => (k === i ? { ...e, ...part(to) } : e)),
      });
      return [
        { name: t("motion.corner"), at: eye.corners[0], color, side: left, move: change((to) => ({ corners: [to, eye.corners[1]] })) },
        { name: t("motion.corner"), at: eye.corners[1], color, side: right, move: change((to) => ({ corners: [eye.corners[0], to] })) },
        { name: t("motion.lidTop"), at: eye.top, color, side: [0, -1], move: change((top) => ({ top })) },
        { name: t("motion.lidBottom"), at: eye.bottom, color, side: [0, 1], move: change((bottom) => ({ bottom })) },
      ];
    });
  }
  const across = chestAxis(motion);
  const side: Point = [motion.chest[0] + across[0] * motion.width, motion.chest[1] + across[1] * motion.width];
  const parts = ["neck", "chest", "waist", "feet"] as const;
  return [
    ...parts.map((part) => ({
      name: t(`motion.${part}`),
      at: motion[part],
      color: BODY,
      move: (m: Movement, to: Point) => ({ ...m, [part]: to }),
    })),
    {
      name: t("motion.width"),
      at: side,
      color: BODY,
      move: (m, to) => ({
        ...m,
        width: Math.max(10, Math.round(Math.hypot(to[0] - m.chest[0], to[1] - m.chest[1]))),
      }),
    },
  ];
}

type Bounds = [number, number, number, number];

/** The picture and the points of the body that are outside of it. */
function boundsOf(pixels?: ImageData, motion?: Movement | null): Bounds {
  const { width, height } = pixels ?? { width: 1, height: 1 };
  const points = motion ? [motion.feet, motion.waist, motion.chest, motion.neck] : [];
  const reach = (of: number, end: number): [number, number] => {
    const [low, high] = [Math.min(0, ...points.map((p) => p[of])), Math.max(end, ...points.map((p) => p[of]))];
    // Enough to drag it further
    const room = end * 0.4;
    return [low < 0 ? low - room : 0, high > end ? high + room : end];
  };
  const [[left, right], [top, bottom]] = [reach(0, width), reach(1, height)];
  return [left, top, right, bottom];
}

/** Makes characters breathe, blink and move their hair. `saves` counts up when a picture was changed. */
export function Motion({ saves, active }: { saves: number; active: boolean }) {
  const { t } = useTranslation();
  const confirm = useConfirm();
  const { overview, revision, reload, guard } = useProject();
  const canFind = finder.use().info?.ready === true;
  const [selected, setSelected] = useState<Selected | null>(null);
  /** What will be saved. Kept while the character stands still, so it can be turned on again. */
  const [wish, setMotion] = useState<Movement | null>(null);
  const motion = wish?.on ? wish : null;
  const [lines, setLines] = useState<Line[]>([]);
  const [mode, setMode] = useState<Mode>("body");
  const [showing, setShowing] = useState<Showing>("points");
  const [erase, setErase] = useState(false);
  const [similar, setSimilar] = useState(true);
  const [radius, setRadius] = useState(24);
  const [busy, setBusy] = useBusy("motion");
  const [message, setMessage] = useState<MessageContent | null>(null);

  const [bounds, setBounds] = useState<Bounds>([0, 0, 1, 1]);

  const page = useRef<HTMLDivElement>(null);
  const view = useRef<PictureViewHandle>(null);
  const pictures = useRef(0);
  const dragged = useRef<{ handle: Handle; index: number } | null>(null);
  const line = useRef<Line | null>(null);

  const versions = overview?.versions ?? [];
  const changed =
    selected !== null &&
    (motion !== null || selected.saved !== null) &&
    (JSON.stringify(wish) !== JSON.stringify(selected.saved) || lines.length > 0);
  guard.current.moving = changed;

  const fail = useCallback((e: unknown) => setMessage({ kind: "problem", text: problemText(e, t) }), [t]);

  const wanted = useRef("");
  const show = useCallback(
    async (item: Version) => {
      wanted.current = item.key;
      try {
        const n = ++pictures.current;
        const [saved, image, hair] = await Promise.all([
          backend.motion(item.key),
          loadImage(pictureUrl(`version/${item.key}`, n), true),
          loadImage(pictureUrl(`hair/${item.key}`, n), true),
        ]);
        if (wanted.current !== item.key) return; // another one was clicked meanwhile
        const pixels = pixelsOf(image);
        const painted = new Painted(pixels, image, hair);
        const moving = new MovingPicture(image, pixels);
        setSelected((old) => {
          old?.moving.free();
          return { item, image, pixels, painted, moving, saved };
        });
        setMotion(saved);
        setBounds(boundsOf(pixels, saved));
        setLines([]);
        setShowing("points");
      } catch (e) {
        if (wanted.current === item.key) fail(e);
      }
    },
    [fail],
  );

  // Only while the page is open: large pictures take a moment. Unsaved work stays
  const shown = useRef(-1);
  useEffect(() => {
    if (!active || shown.current === revision) return;
    shown.current = revision;
    const item = versions.find((v) => v.key === wanted.current) ?? versions[0];
    if (changed && selected && item?.key === selected.item.key) return;
    if (item) void show(item);
    else {
      setSelected(null);
      setMotion(null);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [revision, active]);

  // The effect gets its settings again after every change
  useEffect(() => {
    if (!selected || !motion || showing === "points") return;
    selected.moving.setUp(motion, selected.painted);
    if (showing === "closed") selected.moving.closeEyes();
    view.current?.redraw();
  }, [selected, motion, showing, lines]);

  useEffect(() => {
    if (!selected || showing !== "moving" || !active) return;
    let frame = 0;
    let last = performance.now();
    const next = (now: number) => {
      selected.moving.play((now - last) / 1000);
      last = now;
      view.current?.redraw();
      frame = requestAnimationFrame(next);
    };
    frame = requestAnimationFrame(next);
    return () => cancelAnimationFrame(frame);
  }, [selected, showing, active]);

  const undo = useCallback(() => {
    if (line.current || !selected || busy) return;
    setLines((old) => {
      const next = old.slice(0, -1);
      selected.painted.redraw(next);
      return next;
    });
  }, [selected, busy]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.key.toLowerCase() !== "z" || e.target instanceof HTMLInputElement) return;
      if (!page.current?.getClientRects().length) return;
      e.preventDefault();
      undo();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [undo]);

  const pick = async (item: Version) => {
    if (busy || item.key === selected?.item.key) return;
    const leave =
      !changed ||
      (await confirm({
        title: t("characters.discardTitle"),
        text: t("characters.discardText", { name: selected?.item.label }),
        action: t("characters.discard"),
      }));
    if (!leave) return;
    setMessage(null);
    void show(item);
  };

  /** Looks closely at the eyes, or at everything. */
  const lookAt = (next: Mode, m: Movement | null) => {
    const points = next === "eyes" ? (m?.eyes ?? []).flatMap((e) => [...e.corners, e.top, e.bottom]) : [];
    if (!points.length) return view.current?.fit();
    const [xs, ys] = [points.map((p) => p[0]), points.map((p) => p[1])];
    const [left, top] = [Math.min(...xs), Math.min(...ys)];
    const [w, h] = [Math.max(...xs) - left, Math.max(...ys) - top];
    const room = Math.max(w, h) * 0.6;
    view.current?.show(left - room, top - room, w + 2 * room, h + 2 * room);
  };
  const work = (next: Mode, m: Movement | null = motion) => {
    setMode(next);
    setShowing("points");
    if (next !== mode || next === "eyes") lookAt(next, m);
  };

  const setEyes = (count: number) => {
    if (!motion) return;
    let next = { ...motion, eyes: motion.eyes.slice(0, count) };
    while (next.eyes.length < count) next = { ...next, eyes: [...next.eyes, guessEye(next, next.eyes.length === 1)] };
    setMotion(next);
    work("eyes", next);
  };
  const setHair = (on: boolean) => {
    if (!motion || !selected) return;
    setMotion({ ...motion, hair: on ? { top: guessHairTop(motion), length: 1, strength: 1, waves: 1, speed: 1 } : null });
    work("hair");
  };

  const setBlink = (to: Partial<Movement["blink"]>) =>
    motion && setMotion({ ...motion, blink: { ...motion.blink, ...to } });
  const changeHair = (to: Partial<NonNullable<Movement["hair"]>>) =>
    motion?.hair && setMotion({ ...motion, hair: { ...motion.hair, ...to } });

  const unsureText = (unsure: Unsure[]) => unsure.map((part) => t(`motion.${part}`)).join(", ");

  /** Looks for the body, the eyes and the hair on the picture. How strong and fast it moves stays. */
  const find = async ({ item, painted, pixels }: Selected, old: Movement | null) => {
    const { motion: found, unsure } = await backend.findMotion(item.key);
    painted.load(await loadImage(pictureUrl(`found-hair/${item.key}`, ++pictures.current), true));
    painted.redraw([]);
    setLines([]);
    const { sway, legs, breathing, steady, blink } = old ?? found;
    const hair = found.hair && { ...found.hair, ...(old?.hair && { ...old.hair, top: found.hair.top }) };
    const next = { ...found, sway, legs, breathing, steady, blink, hair };
    setMotion(next);
    setBounds(boundsOf(pixels, next));
    setMessage({
      kind: "info",
      text: unsure.length ? t("motion.foundPart", { parts: unsureText(unsure) }) : t("motion.found"),
    });
    return next;
  };
  const findAgain = async () => {
    if (!selected || !motion) return;
    setBusy(true);
    setMessage({ kind: "busy", text: t("motion.finding") });
    try {
      // Values that were never saved are only a first guess
      const next = await find(selected, selected.saved && motion);
      setShowing("points");
      if (mode === "eyes") lookAt(mode, next);
    } catch (e) {
      fail(e);
    }
    setBusy(false);
  };

  const never = versions.filter((v) => !v.motion).length;
  /** Everyone who was never set up. */
  const findAll = async () => {
    const ok = await confirm({
      title: t("motion.allTitle", { count: never }),
      text: t("motion.allText"),
      action: t("motion.allAction"),
    });
    if (!ok) return;
    setBusy(true);
    const progress = (part: number) =>
      setMessage({ kind: "busy", text: t("motion.allBusy", { percent: Math.floor(part * 100) }) });
    progress(0);
    try {
      const done = await backend.findAllMotion(progress);
      const labels = done
        .filter((d) => d.unsure.length)
        .map((d) => `${versions.find((v) => v.key === d.key)?.label}: ${unsureText(d.unsure)}`);
      const text = t("motion.allDone", { count: done.length });
      setMessage({ kind: "done", text: labels.length ? `${text}\n\n${t("motion.allUnsure")}\n${labels.join("\n")}` : text });
    } catch (e) {
      fail(e);
    }
    // Also after a problem: some may be done
    await reload();
    if (selected) await show(selected.item);
    setBusy(false);
  };

  /** For the first time: like another version of the same pose, else it is looked for, or a guess. */
  const setUp = async () => {
    if (!selected) return;
    const { item, painted, pixels } = selected;
    setBusy(true);
    setMessage(null);
    try {
      const other = await backend.poseMotion(item.key);
      if (!other && canFind) {
        setMessage({ kind: "busy", text: t("motion.finding") });
        await find(selected, null);
        setBusy(false);
        return;
      }
      if (other) {
        painted.load(await loadImage(pictureUrl(`pose-hair/${item.key}`, ++pictures.current), true));
        painted.redraw([]);
        setMessage({ kind: "info", text: t("motion.fromPose") });
      }
      const next = other ? { ...other, on: true } : guess(pixels);
      setMotion(next);
      setBounds(boundsOf(pixels, next));
    } catch (e) {
      fail(e);
    }
    setBusy(false);
  };

  const save = async () => {
    if (!selected || !wish) return;
    setBusy(true);
    setMessage({ kind: "busy", text: t("characters.saving") });
    try {
      const { item, painted } = selected;
      const { hair } = wish;
      const length = hair ? painted.length(hair.top) : 0;
      // Without any painted hair there is nothing to move
      const next = { ...wish, hair: hair && length ? { ...hair, length } : null };
      await backend.saveMotion(item.key, next, await painted.file());
      setLines([]);
      setSelected({ ...selected, saved: wish });
      await reload();
      const now = versions.find((v) => v.key === item.key);
      if (now) await show(now);
      const text = t(next.on ? "motion.saved" : "motion.stopped");
      setMessage({ kind: "done", text: hair && !next.hair ? `${text}\n\n${t("motion.noHair")}` : text });
    } catch (e) {
      fail(e);
    }
    setBusy(false);
  };

  const handles = motion && showing === "points" ? handlesOf(motion, mode, t) : [];
  const painting = mode === "hair" && !!motion?.hair && showing === "points";

  const overlay = (context: CanvasRenderingContext2D, place: (p: Point) => Point) => {
    if (!motion || !selected || showing !== "points") return;
    const path = (points: Point[], color: string, close = false) => {
      for (const [style, width] of [["rgb(0 0 0 / 60%)", 4], [color, 1.5]] as const) {
        context.strokeStyle = style;
        context.lineWidth = width;
        context.beginPath();
        points.map(place).forEach(([x, y], i) => (i ? context.lineTo(x, y) : context.moveTo(x, y)));
        if (close) context.closePath();
        context.stroke();
      }
    };
    if (mode === "body") {
      const across = chestAxis(motion);
      const side = (n: number): Point => [motion.chest[0] + across[0] * n, motion.chest[1] + across[1] * n];
      path([motion.feet, motion.waist, motion.chest, motion.neck], BODY);
      path([side(-motion.width), side(motion.width)], BODY);
    } else if (mode === "hair") {
      const [x, y] = place([0, 0]);
      const [right, bottom] = place([selected.pixels.width, selected.pixels.height]);
      context.globalAlpha = 0.45;
      context.drawImage(selected.painted.tinted, x, y, right - x, bottom - y);
      context.globalAlpha = 1;
    }
    // Also while painting: hair must not cover an eye that is open
    if (mode !== "body") {
      motion.eyes.forEach((e, i) => path([e.corners[0], e.top, e.corners[1], e.bottom], EYES[i], true));
    }
    context.font = "12px system-ui, sans-serif";
    context.textBaseline = "middle";
    for (const { at, color, name, side: [dx, dy] = [1, 0] } of handles) {
      const [x, y] = place(at);
      context.beginPath();
      context.arc(x, y, 6, 0, 2 * Math.PI);
      context.fillStyle = color;
      context.fill();
      context.lineWidth = 2;
      context.strokeStyle = "#000";
      context.stroke();
      context.lineWidth = 3;
      context.textAlign = dx ? (dx > 0 ? "left" : "right") : "center";
      const [tx, ty] = [x + dx * 11, y + dy * 16];
      context.strokeText(name, tx, ty);
      context.fillStyle = "#fff";
      context.fillText(name, tx, ty);
    }
  };

  const onPress = (point: Point, zoom: number) => {
    if (busy || !motion || !selected) return;
    let nearest = NEAR / zoom;
    dragged.current = null;
    handles.forEach((handle, index) => {
      const away = Math.hypot(handle.at[0] - point[0], handle.at[1] - point[1]);
      if (away < nearest) [nearest, dragged.current] = [away, { handle, index }];
    });
    if (dragged.current || !painting) return;
    line.current = { erase, similar, eyes: motion!.eyes, radius: radius / zoom, points: [point] };
    selected.painted.draw(line.current, line.current.points);
    view.current?.redraw();
  };
  const onDrag = (point: Point) => {
    if (!motion || !selected) return;
    if (dragged.current) {
      const { width, height } = selected.pixels;
      // The waist of a close-up is below the picture
      const more = mode === "body" ? 2 : 0;
      const inside = (n: number, end: number) =>
        Math.round(Math.min(end * (1 + more), Math.max(-end * more, n)) * 2) / 2;
      const to: Point = [inside(point[0], width), inside(point[1], height)];
      // The other points of the same eye may have moved since the click
      setMotion(handles[dragged.current.index].move(motion, to));
    } else if (line.current) {
      line.current.points.push(point);
      selected.painted.draw(line.current, line.current.points.slice(-2));
      view.current?.redraw();
    }
  };
  const onRelease = () => {
    const done = line.current;
    if (dragged.current) setBounds(boundsOf(selected?.pixels, motion));
    line.current = dragged.current = null;
    if (done) setLines((old) => [...old, done]);
  };

  /** 100% is normal. */
  const slider = (label: string, value: number, change: (to: number) => void, min = 0, max = 2) => (
    <div className="space-y-2 text-sm">
      <div className="flex justify-between">
        {label}
        <span className="text-muted-foreground tabular-nums">{Math.round(value * 100)}%</span>
      </div>
      <Slider
        aria-label={label}
        min={min}
        max={max}
        step={0.05}
        value={[value]}
        disabled={busy}
        onValueChange={(v) => change(single(v))}
      />
    </div>
  );
  /** How strong and how fast. */
  const sliders = (part: MotionPart, change: (to: Partial<MotionPart>) => void) => (
    <>
      {slider(t("motion.strength"), part.strength, (strength) => change({ strength }))}
      {slider(t("motion.speed"), part.speed, (speed) => change({ speed }), 0.3, 3)}
    </>
  );
  const heading = (title: string, on: boolean, toggle: (on: boolean) => void) => (
    <label className="flex items-center justify-between gap-2 text-sm font-medium">
      {title}
      <Switch checked={on} disabled={busy} onCheckedChange={toggle} />
    </label>
  );

  return (
    <div ref={page} className="flex h-full">
      <VersionList
        label={t("tabs.motion")}
        versions={versions}
        current={selected?.item.key}
        disabled={busy}
        revision={saves}
        onPick={(item) => void pick(item)}
      />
      <section className="flex min-w-0 flex-1 flex-col">
        {motion && (
          <div className="flex min-h-12 shrink-0 flex-wrap items-center gap-x-3 gap-y-1.5 border-b px-3 py-1.5 text-sm">
            <Button size="sm" onClick={() => setShowing(showing === "moving" ? "points" : "moving")}>
              {showing === "moving" ? <Pause /> : <Play />}
              {t(showing === "moving" ? "motion.stop" : "motion.play")}
            </Button>
            <ToggleGroup
              variant="outline"
              size="sm"
              spacing={0}
              value={showing === "points" ? [mode] : []}
              onValueChange={([next]) => work((next as Mode | undefined) ?? mode)}
            >
              <ToggleGroupItem value="body">{t("motion.body")}</ToggleGroupItem>
              <ToggleGroupItem value="eyes">{t("motion.eyes")}</ToggleGroupItem>
              <ToggleGroupItem value="hair">{t("motion.hair")}</ToggleGroupItem>
            </ToggleGroup>
            {mode === "eyes" && motion.eyes.length > 0 && showing !== "moving" && (
              <Button
                variant={showing === "closed" ? "default" : "outline"}
                size="sm"
                aria-pressed={showing === "closed"}
                onClick={() => setShowing(showing === "closed" ? "points" : "closed")}
              >
                <EyeIcon /> {t("motion.close")}
              </Button>
            )}
            {painting && (
              <>
                <ToggleGroup
                  variant="outline"
                  size="sm"
                  spacing={0}
                  value={[erase ? "erase" : "paint"]}
                  onValueChange={([next]) => next && setErase(next === "erase")}
                >
                  <ToggleGroupItem value="paint">{t("motion.paint")}</ToggleGroupItem>
                  <ToggleGroupItem value="erase">{t("tools.erase")}</ToggleGroupItem>
                </ToggleGroup>
                <div className="flex items-center gap-2">
                  {t("tools.brush")}
                  <div className="w-20">
                    <Slider
                      aria-label={t("tools.brush")}
                      min={3}
                      max={80}
                      value={[radius]}
                      onValueChange={(v) => setRadius(single(v))}
                    />
                  </div>
                </div>
                {!erase && (
                  <label className="flex items-center gap-2" title={t("motion.similarHint")}>
                    <Checkbox checked={similar} onCheckedChange={(on) => setSimilar(on)} />
                    {t("motion.similar")}
                  </label>
                )}
                <Button variant="outline" size="sm" disabled={busy || !lines.length} onClick={undo}>
                  <Undo2 /> {t("tools.undo")}
                </Button>
              </>
            )}
            <ZoomTools view={view} hint={mode === "eyes"} />
          </div>
        )}
        <div className="relative min-h-0 flex-1 bg-neutral-800">
          {versions.length === 0 && (
            <p className="absolute inset-x-0 top-1/3 z-10 text-center text-sm text-neutral-300">{t("characters.none")}</p>
          )}
          <PictureView
            ref={view}
            image={selected ? (motion && showing !== "points" ? selected.moving.canvas : selected.image) : null}
            width={selected?.pixels.width ?? 1}
            height={selected?.pixels.height ?? 1}
            room={motion && showing !== "points" ? roomOf(motion) : 0}
            bounds={motion && mode === "body" && showing === "points" ? bounds : undefined}
            background={cssColor(overview?.background ?? [21, 33, 31])}
            brush={painting ? radius : undefined}
            overlay={overlay}
            onPress={onPress}
            onDrag={onDrag}
            onRelease={onRelease}
          />
        </div>
      </section>
      <aside className="flex w-80 shrink-0 flex-col border-l">
        <div className="min-h-0 flex-1 space-y-6 overflow-y-auto p-4">
          {selected && (
            <section className="space-y-2">
              {heading(t("motion.on"), motion !== null, (on) => {
                if (wish) setMotion({ ...wish, on });
                else void setUp();
                if (on) work("body");
              })}
              <p className="text-xs text-muted-foreground">{t(motion ? "motion.hint" : "motion.offHint")}</p>
              {motion && canFind && (
                <Button variant="outline" size="sm" disabled={busy} onClick={() => void findAgain()}>
                  <WandSparkles /> {t("motion.find")}
                </Button>
              )}
              {!motion && canFind && never > 0 && (
                <Button variant="outline" size="sm" disabled={busy || changed} onClick={() => void findAll()}>
                  <WandSparkles /> {t("motion.all", { count: never })}
                </Button>
              )}
              <finder.Hint />
            </section>
          )}
          {motion && (
            <>
              <section className="space-y-3">
                <h2 className="text-sm font-medium">{t("motion.body")}</h2>
                <p className="text-xs text-muted-foreground">{t("motion.bodyHint")}</p>
              </section>
              {(["sway", "legs", "breathing"] as const).map((part) => (
                <section key={part} className="space-y-3">
                  {heading(t(`motion.${part}`), motion[part].strength > 0, (on) =>
                    setMotion({ ...motion, [part]: { ...motion[part], strength: on ? 1 : 0 } }),
                  )}
                  {motion[part].strength > 0 &&
                    sliders(motion[part], (to) => setMotion({ ...motion, [part]: { ...motion[part], ...to } }))}
                </section>
              ))}
              {(motion.sway.strength > 0 || motion.legs.strength > 0 || motion.breathing.strength > 0) && (
                <section className="space-y-3">
                  <h2 className="text-sm font-medium">{t("motion.rhythm")}</h2>
                  <ToggleGroup
                    variant="outline"
                    size="sm"
                    spacing={0}
                    disabled={busy}
                    value={[motion.steady ? "steady" : "random"]}
                    onValueChange={([next]) => next && setMotion({ ...motion, steady: next === "steady" })}
                  >
                    <ToggleGroupItem value="random">{t("motion.random")}</ToggleGroupItem>
                    <ToggleGroupItem value="steady">{t("motion.steady")}</ToggleGroupItem>
                  </ToggleGroup>
                  <p className="text-xs text-muted-foreground">{t("motion.rhythmHint")}</p>
                </section>
              )}
              <section className="space-y-3">
                {heading(t("motion.blink"), motion.eyes.length > 0, (on) => setEyes(on ? 2 : 0))}
                {motion.eyes.length > 0 && (
                  <>
                    <p className="text-xs text-muted-foreground">{t("motion.eyesHint")}</p>
                    <ToggleGroup
                      variant="outline"
                      size="sm"
                      spacing={0}
                      value={[String(motion.eyes.length)]}
                      onValueChange={([next]) => next && setEyes(Number(next))}
                    >
                      <ToggleGroupItem value="1">{t("motion.oneEye")}</ToggleGroupItem>
                      <ToggleGroupItem value="2">{t("motion.twoEyes")}</ToggleGroupItem>
                    </ToggleGroup>
                    {slider(t("motion.speed"), motion.blink.speed, (speed) => setBlink({ speed }), 0.3, 3)}
                    {slider(t("motion.pause"), motion.blink.pause, (pause) => setBlink({ pause }), 0.3, 3)}
                    {slider(
                      t("motion.lash"),
                      motion.blink.lash,
                      (lash) => {
                        setBlink({ lash });
                        setMode("eyes");
                        setShowing("closed");
                      },
                      0.1,
                      0.8,
                    )}
                  </>
                )}
              </section>
              <section className="space-y-3">
                {heading(t("motion.hairMoves"), motion.hair !== null, setHair)}
                {motion.hair && (
                  <>
                    <p className="text-xs text-muted-foreground">{t("motion.hairHint")}</p>
                    {sliders(motion.hair, changeHair)}
                    {slider(t("motion.waves"), motion.hair.waves, (waves) => changeHair({ waves }))}
                  </>
                )}
              </section>
            </>
          )}
        </div>
        <div className="grid shrink-0 grid-cols-1 gap-2 border-t p-4">
          <Button size="lg" disabled={busy || !changed} onClick={() => void save()}>
            {t("characters.save")}
          </Button>
          <Message message={message} />
        </div>
      </aside>
    </div>
  );
}
