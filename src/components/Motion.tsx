import { useCallback, useEffect, useRef, useState } from "react";
import { CircleHelp, Copy, Eye as EyeIcon, Pause, Play, Undo2, WandSparkles } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useConfirm } from "@/components/Confirm";
import { CopyDialog, copyTargets } from "@/components/CopyDialog";
import { finder } from "@/components/Finder";
import { BrushSize } from "@/components/BrushSize";
import { Info } from "@/components/Info";
import { Message, type MessageContent } from "@/components/Message";
import { MotionGuide, numberOf } from "@/components/MotionGuide";
import { ZoomTools } from "@/components/PictureTools";
import { PictureView, type PictureViewHandle } from "@/components/PictureView";
import { UndoButton } from "@/components/UndoButton";
import { VersionList } from "@/components/VersionList";
import {
  backend,
  loadImage,
  nextRevision,
  pictureUrl,
  problemText,
  type Motion as Movement,
  type MotionPart,
  type Point,
  type Unsure,
  type Version,
} from "@/lib/backend";
import { resized, usable, useBrushKeys } from "@/lib/brush";
import { cssColor } from "@/lib/color";
import { CHECK, CHECK_COLOR } from "@/lib/screen";
import { shrunk } from "@/lib/canvas";
import { useCopy } from "@/lib/copy";
import { useHistory, useUndoKey } from "@/lib/history";
import { PAINTS } from "@/lib/settings";
import {
  aroundEyes,
  chestAxis,
  closedEyes,
  guess,
  guessEye,
  guessHairTop,
  guessHead,
  jointsOf,
  MovingPicture,
  outline,
  Painted,
  pixelsOf,
  roomOf,
  type Line,
} from "@/lib/motion";
import { useBusy, useProject } from "@/project/ProjectContext";
import { useSettings } from "@/settings/SettingsContext";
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
  /** The painted hair as it was saved. */
  hair: HTMLImageElement | null;
}

type Mode = "body" | "eyes" | "hair";
/** Where a body bends, next to the points that every one needs. */
type Joint = "head" | "hips" | "knees";
const JOINTS: Joint[] = ["head", "hips", "knees"];
type Showing = "points" | "moving" | "closed";

/** A point that can be dragged. */
interface Handle {
  name: string;
  /** Which one it is in the guide. */
  number: number;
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

function handlesOf(motion: Movement, mode: Mode, paint: string, t: (key: string) => string): Handle[] {
  if (mode === "hair") {
    const { hair } = motion;
    if (!hair) return [];
    const move = (m: Movement, top: Point) => (m.hair ? { ...m, hair: { ...m.hair, top } } : m);
    return [{ name: t("motion.hairTop"), number: numberOf(mode, "hairTop"), at: hair.top, color: paint, move }];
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
      const named = (step: string) => ({ name: t(`motion.${step}`), number: numberOf(mode, step), color });
      return [
        { ...named("corner"), at: eye.corners[0], side: left, move: change((to) => ({ corners: [to, eye.corners[1]] })) },
        { ...named("corner"), at: eye.corners[1], side: right, move: change((to) => ({ corners: [eye.corners[0], to] })) },
        { ...named("lidTop"), at: eye.top, side: [0, -1], move: change((top) => ({ top })) },
        { ...named("lidBottom"), at: eye.bottom, side: [0, 1], move: change((bottom) => ({ bottom })) },
      ];
    });
  }
  const across = chestAxis(motion);
  const side: Point = [motion.chest[0] + across[0] * motion.width, motion.chest[1] + across[1] * motion.width];
  const named = (step: string) => ({ name: t(`motion.${step}`), number: numberOf(mode, step), color: BODY });
  const parts = ["neck", "chest", "waist", "feet"] as const;
  return [
    ...parts.map((part) => ({
      ...named(part),
      at: motion[part],
      move: (m: Movement, to: Point) => ({ ...m, [part]: to }),
    })),
    ...JOINTS.flatMap((part) => {
      const at = motion[part];
      const move = (m: Movement, to: Point) => ({ ...m, [part]: to });
      return at ? [{ ...named(part), at, move }] : [];
    }),
    {
      ...named("width"),
      at: side,
      move: (m, to) => {
        const [x, y] = [to[0] - m.chest[0], to[1] - m.chest[1]];
        const width = Math.hypot(x, y);
        // Too close to the middle it has no direction
        return width < 10 ? { ...m, width: 10 } : { ...m, width, angle: Math.atan2(y, x) };
      },
    },
  ];
}

/** Adds a joint where it probably is, or takes it away. */
function withJoint(motion: Movement, part: Joint, on: boolean): Movement {
  const [knees, hips] = jointsOf(motion);
  const usual = { head: guessHead(motion), hips, knees };
  return { ...motion, [part]: on ? usual[part] : null };
}

/** The line from the feet to the head, with the joints that were placed. */
const lineOf = ({ feet, knees, hips, waist, chest, neck, head }: Movement) =>
  [feet, knees, hips, waist, chest, neck, head].filter((p): p is Point => !!p);

type Bounds = [number, number, number, number];

/** The picture and the points of the body that are outside of it. */
function boundsOf(pixels?: ImageData, motion?: Movement | null): Bounds {
  const { width, height } = pixels ?? { width: 1, height: 1 };
  const points = motion ? lineOf(motion) : [];
  const reach = (of: number, end: number): [number, number] => {
    const [low, high] = [Math.min(0, ...points.map((p) => p[of])), Math.max(end, ...points.map((p) => p[of]))];
    // Enough to drag it further
    const room = end * 0.4;
    return [low < 0 ? low - room : 0, high > end ? high + room : end];
  };
  const [[left, right], [top, bottom]] = [reach(0, width), reach(1, height)];
  return [left, top, right, bottom];
}

interface MotionProps {
  /** What was added or picked last on the other pages. This page shows it too when it is opened. */
  selectedKey: string | null;
  /** Counts up when a picture was changed. */
  saves: number;
  active: boolean;
}

/** Makes characters breathe, blink and move their hair. */
export function Motion({ selectedKey, saves, active }: MotionProps) {
  const { t } = useTranslation();
  const confirm = useConfirm();
  const { overview, revision, reload, guard } = useProject();
  const canFind = finder.use().info?.ready === true;
  const [selected, setSelected] = useState<Selected | null>(null);
  /** What will be saved. Kept while the character stands still, so it can be turned on again. */
  const [wish, setMotion] = useState<Movement | null>(null);
  const motion = wish?.on ? wish : null;
  /** The painted hair is this picture and the lines that were drawn since. */
  const [hairFrom, setHairFrom] = useState<HTMLImageElement | null>(null);
  const [lines, setLines] = useState<Line[]>([]);
  const [mode, setMode] = useState<Mode>("body");
  const [showing, setShowing] = useState<Showing>("points");
  /** On the hair: move its point, or paint. */
  const [tool, setTool] = useState<"move" | "paint" | "erase">("paint");
  const erase = tool === "erase";
  const [similar, setSimilar] = useState(true);
  const [radius, setRadius] = useState(24);
  const [zoom, setZoom] = useState(1);
  const [busy, setBusy] = useBusy("motion");
  const [message, setMessage] = useState<MessageContent | null>(null);
  const { copy, takeBack, canTakeBack } = useCopy("motion", setMessage);
  /** Asking for the versions. */
  const [copying, setCopying] = useState(false);

  const [bounds, setBounds] = useState<Bounds>([0, 0, 1, 1]);

  const page = useRef<HTMLDivElement>(null);
  const view = useRef<PictureViewHandle>(null);
  const spare = useRef<HTMLCanvasElement[]>([]);
  const { settings, updateSettings } = useSettings();
  /** Yellow behind the picture while hair is painted. null: if the hair can be seen better that way. */
  const [yellow, setYellow] = useState<boolean | null>(null);
  const [yellowIsBetter, setYellowIsBetter] = useState(true);
  /** The name of the point that is dragged. */
  const [grabbed, setGrabbed] = useState<string | null>(null);
  const dragged = useRef<{ handle: Handle; index: number } | null>(null);
  const line = useRef<Line | null>(null);

  const versions = overview?.versions ?? [];
  const changed =
    selected !== null &&
    (motion !== null || selected.saved !== null) &&
    (JSON.stringify(wish) !== JSON.stringify(selected.saved) || lines.length > 0 || hairFrom !== selected.hair);
  guard.current.moving = changed;

  const fail = useCallback((e: unknown) => setMessage({ kind: "problem", text: problemText(e, t) }), [t]);

  const wanted = useRef("");
  const latest = useRef({ key: "", background: [21, 33, 31] as readonly number[] });
  latest.current.background = overview?.background ?? [21, 33, 31];
  const history = useHistory({ wish, hairFrom, lines }, (old) => {
    if (!selected) return;
    selected.painted.load(old.hairFrom);
    selected.painted.redraw(old.lines);
    setMotion(old.wish);
    setHairFrom(old.hairFrom);
    setLines(old.lines);
    setBounds(boundsOf(selected.pixels, old.wish));
  });
  const { opened } = history;
  const show = useCallback(
    async (item: Version, keepSteps = false) => {
      wanted.current = item.key;
      try {
        const n = nextRevision();
        const [saved, image, hair] = await Promise.all([
          backend.motion(item.key),
          loadImage(pictureUrl(`free/${item.key}`, n), true),
          loadImage(pictureUrl(`hair/${item.key}`, n), true),
        ]);
        if (wanted.current !== item.key) return; // another one was clicked meanwhile
        const pixels = pixelsOf(image);
        const painted = new Painted(pixels, image, hair);
        const [color, behind] = [painted.color(), latest.current.background];
        const away = (from: readonly number[]) => Math.hypot(...from.map((n, i) => n - (color ?? behind)[i]));
        setYellowIsBetter(away(CHECK) > away(behind));
        if (latest.current.key !== item.key) setYellow(null);
        latest.current.key = item.key;
        const moving = new MovingPicture(image, pixels);
        setSelected((old) => {
          old?.moving.free();
          return { item, image, pixels, painted, moving, saved, hair };
        });
        // What was saved can still be taken back
        opened(keepSteps);
        setMotion(saved);
        setHairFrom(hair);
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
  const saving = useRef(false);
  const followed = useRef<string | null>(null);
  useEffect(() => {
    if (!active) return;
    const next = selectedKey === followed.current ? undefined : versions.find((v) => v.key === selectedKey);
    if (next) followed.current = selectedKey;
    if (next && !changed && !busy && next.id !== selected?.item.id) {
      shown.current = revision;
      setMessage(null);
      void show(next);
      return;
    }
    if (shown.current === revision) return;
    shown.current = revision;
    // It may have another name since then, or its old name may belong to another one
    const mine = selected?.item.key === wanted.current ? selected.item : null;
    const item = versions.find((v) => (mine ? v.id === mine.id : v.key === wanted.current)) ?? versions[0];
    if (changed && selected && item?.id === selected.item.id) {
      wanted.current = latest.current.key = item.key;
      setSelected({ ...selected, item });
      return;
    }
    if (item) void show(item, saving.current);
    else {
      opened(false);
      setSelected(null);
      setMotion(null);
      setHairFrom(null);
      setLines([]);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [revision, active, selectedKey]);

  // The effect gets its settings again after every change
  useEffect(() => {
    if (!selected || !motion || showing === "points") return;
    selected.moving.setUp(motion, selected.painted);
    if (showing === "closed") selected.moving.closeEyes();
    view.current?.redraw();
  }, [selected, motion, showing, lines, hairFrom]);

  // The face behind the eyes is filled in by the backend, as for the wallpaper
  const eyes = motion?.eyes;
  const still = showing === "points";
  const closed = showing === "closed";
  useEffect(() => {
    if (!selected || !eyes?.length || still) return;
    let wanted = true;
    const { area, part } = aroundEyes(eyes, selected.pixels, selected.painted);
    backend.closedEyes(area, eyes, part).then((bytes) => {
      if (!wanted) return;
      selected.moving.setFace(closedEyes(area, eyes.length, bytes));
      if (closed) selected.moving.closeEyes();
      view.current?.redraw();
    }, fail);
    return () => {
      wanted = false;
    };
  }, [selected, eyes, still, closed, lines, hairFrom, fail]);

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

  const undo = () => {
    if (busy) return;
    setMessage(null);
    history.undo();
  };
  useUndoKey(page, undo);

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

  const loadHair = async ({ painted }: Selected, from: string) => {
    const hair = await loadImage(pictureUrl(from, nextRevision()), true);
    painted.load(hair);
    painted.redraw([]);
    setHairFrom(hair);
    setLines([]);
  };
  const showFound = (next: Movement, { pixels }: Selected, unsure: Unsure[]) => {
    setMotion(next);
    setBounds(boundsOf(pixels, next));
    setMessage({
      kind: "info",
      text: unsure.length ? t("motion.foundPart", { parts: unsureText(unsure) }) : t("motion.found"),
    });
  };
  /** Looks for the body, the eyes and the hair on the picture. */
  const findEverything = async (on: Selected) => {
    const { motion: found, unsure } = await backend.findMotion(on.item.key);
    await loadHair(on, `found-hair/${on.item.key}`);
    showFound(found, on, unsure);
  };
  /** Only one of them. The others stay, and how strong and fast it moves. */
  const findPart = async (part: Mode, on: Selected, old: Movement) => {
    const { motion: found, unsure } = await backend.findMotion(on.item.key);
    const nothing = part === "eyes" ? !found.eyes.length : part === "hair" && !found.hair;
    if (nothing) {
      setMessage({ kind: "info", text: t("motion.notFound") });
      return;
    }
    const next = { ...old };
    if (part === "eyes") next.eyes = found.eyes;
    else if (part === "hair") {
      next.hair = found.hair && { ...found.hair, ...old.hair, top: found.hair.top };
      await loadHair(on, `found-hair/${on.item.key}`);
    } else {
      const { feet, knees, hips, waist, chest, width, angle, neck, head, sway, legs, breathing } = found;
      Object.assign(next, { feet, knees, hips, waist, chest, width, angle, neck, head });
      // Nobody has chosen these yet, so they can fit the pose
      const first = !on.saved && [old.sway, old.legs, old.breathing].every((p) => p.strength === 1 && p.speed === 1);
      if (first) Object.assign(next, { sway, legs, breathing });
    }
    showFound(next, on, unsure.filter((u) => u === part));
    if (part === "eyes") lookAt(part, next);
  };
  const findAgain = async () => {
    if (!selected || !motion) return;
    setBusy(true);
    setMessage({ kind: "busy", text: t(`motion.finding.${mode}`) });
    try {
      setShowing("points");
      await findPart(mode, selected, motion);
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
    const { item, pixels } = selected;
    setBusy(true);
    setMessage(null);
    try {
      const other = await backend.poseMotion(item.key);
      if (!other && canFind) {
        setMessage({ kind: "busy", text: t("motion.finding.all") });
        await findEverything(selected);
        setBusy(false);
        return;
      }
      if (other) {
        await loadHair(selected, `pose-hair/${item.key}`);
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

  /** Returns what was saved, null if that did not work. */
  const save = async (): Promise<Movement | null> => {
    if (!selected || !wish) return null;
    let saved: Movement | null = null;
    setBusy(true);
    setMessage({ kind: "busy", text: t("characters.saving") });
    try {
      const { item, painted } = selected;
      const { hair } = wish;
      const length = hair ? painted.length(hair.top) : 0;
      // Without any painted hair there is nothing to move
      const next = { ...wish, hair: hair && length ? { ...hair, length } : null };
      await backend.saveMotion(item.key, next, await painted.file());
      saved = next;
      saving.current = true;
      opened(true);
      setLines([]);
      setSelected({ ...selected, saved: wish });
      await reload();
      const now = versions.find((v) => v.key === item.key);
      if (now) await show(now, true);
      const text = t(next.on ? "motion.saved" : "motion.stopped");
      setMessage({ kind: "done", text: hair && !next.hair ? `${text}\n\n${t("motion.noHair")}` : text });
    } catch (e) {
      fail(e);
    }
    saving.current = false;
    setBusy(false);
    return saved;
  };

  /** Only the body, the eyes or the hair, whichever is open. */
  const copyTo = async (to: string[]) => {
    setCopying(false);
    if (!selected) return;
    const from = changed ? await save() : wish;
    // Hair without anything painted is not saved
    if (!from || (mode === "hair" && !from.hair)) return;
    setBusy(true);
    saving.current = true;
    try {
      await copy(selected.item.key, mode, t(`motion.${mode}`), to);
    } catch (e) {
      fail(e);
    }
    saving.current = false;
    setBusy(false);
  };
  const takeCopyBack = async () => {
    setBusy(true);
    try {
      await takeBack();
    } catch (e) {
      fail(e);
    }
    setBusy(false);
  };
  const targets = selected ? copyTargets(selected.item, versions) : [];
  const canCopy = mode === "body" || (mode === "eyes" ? !!motion?.eyes.length : !!motion?.hair);

  const handles = motion && showing === "points" ? handlesOf(motion, mode, settings.paint, t) : [];
  const painting = mode === "hair" && !!motion?.hair && showing === "points";
  const brushing = painting && tool !== "move";

  const onBrushSize = (larger: boolean) => setRadius((r) => resized(r, larger, zoom));
  const onErase = (next: boolean) => setTool(next ? "erase" : "paint");
  useBrushKeys(page, painting ? { onSize: onBrushSize, onErase, onMove: () => setTool("move") } : null);

  const onYellow = painting && (yellow ?? yellowIsBetter);
  selected?.painted.setPaint(settings.paint);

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
      path(lineOf(motion), BODY);
      path([side(-motion.width), side(motion.width)], BODY);
    } else if (mode === "hair") {
      const [x, y] = place([0, 0]);
      const [right, bottom] = place([selected.pixels.width, selected.pixels.height]);
      context.globalAlpha = 0.45;
      context.drawImage(shrunk(selected.painted.tinted, (right - x) / selected.pixels.width, spare.current), x, y, right - x, bottom - y);
      context.globalAlpha = 1;
    }
    // Also while painting: hair must not cover an eye that is open
    if (mode !== "body") {
      motion.eyes.forEach((e, i) => path(outline(e), EYES[i], true));
    }
    context.textBaseline = "middle";
    for (const { at, color, name, number, side: [dx, dy] = [1, 0] } of handles) {
      const [x, y] = place(at);
      context.beginPath();
      context.arc(x, y, 8, 0, 2 * Math.PI);
      context.fillStyle = color;
      context.fill();
      context.lineWidth = 2;
      context.strokeStyle = "#000";
      context.stroke();
      context.font = "bold 11px system-ui, sans-serif";
      context.textAlign = "center";
      context.fillStyle = "#000";
      context.fillText(String(number), x, y + 0.5);
      context.font = "12px system-ui, sans-serif";
      context.lineWidth = 3;
      context.textAlign = dx ? (dx > 0 ? "left" : "right") : "center";
      const [tx, ty] = [x + dx * 13, y + dy * 18];
      context.strokeText(name, tx, ty);
      context.fillStyle = "#fff";
      context.fillText(name, tx, ty);
    }
  };

  const onPress = (point: Point, zoom: number) => {
    if (busy || !motion || !selected) return;
    let nearest = NEAR / zoom;
    dragged.current = null;
    // The brush paints everywhere, also on the point
    (brushing ? [] : handles).forEach((handle, index) => {
      const away = Math.hypot(handle.at[0] - point[0], handle.at[1] - point[1]);
      if (away < nearest) [nearest, dragged.current] = [away, { handle, index }];
    });
    const found = dragged.current as { handle: Handle } | null;
    setGrabbed(found?.handle.name ?? null);
    if (found || !brushing) return;
    line.current = { erase, similar, eyes: motion!.eyes, radius: usable(radius, zoom) / zoom, points: [point] };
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
    setGrabbed(null);
    if (!done) return;
    selected?.painted.finish(done);
    view.current?.redraw();
    setLines((old) => [...old, done]);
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
  const heading = (name: string, on: boolean, toggle: (on: boolean) => void, info?: string) => (
    <div className="flex items-center gap-1 text-sm font-medium">
      <label htmlFor={`motion-${name}`}>{t(`motion.${name}`)}</label>
      {info && <Info text={t(`motion.${info}`)} />}
      <Switch id={`motion-${name}`} className="ml-auto" checked={on} disabled={busy} onCheckedChange={toggle} />
    </div>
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
            <UndoButton disabled={busy || !history.canUndo} onUndo={undo} />
            {mode === "body" && showing === "points" && (
              <div className="flex items-center gap-1">
                {t("motion.joints")}
                <Info text={t("motion.jointsHint")} below />
                {JOINTS.map((part) => (
                  <label key={part} className="ml-2 flex items-center gap-1.5">
                    <Checkbox checked={!!motion[part]} onCheckedChange={(on) => setMotion(withJoint(motion, part, on))} />
                    {t(`motion.${part}`)}
                  </label>
                ))}
              </div>
            )}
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
                  value={[tool]}
                  onValueChange={([next]) => next && setTool(next as typeof tool)}
                >
                  <ToggleGroupItem value="move" title={t("motion.moveHint")}>{t("motion.move")}</ToggleGroupItem>
                  <ToggleGroupItem value="paint">{t("motion.paint")}</ToggleGroupItem>
                  <ToggleGroupItem value="erase">{t("tools.erase")}</ToggleGroupItem>
                </ToggleGroup>
                <BrushSize radius={radius} onRadius={setRadius} zoom={zoom} hint={t("motion.brushHint")} />
                <label className={`flex items-center gap-2 ${tool === "paint" ? "" : "opacity-50"}`} title={t("motion.similarHint")}>
                  <Checkbox checked={similar} disabled={tool !== "paint"} onCheckedChange={(on) => setSimilar(on)} />
                  {t("motion.similar")}
                </label>
                <label className="flex items-center gap-2" title={t("motion.yellowHint")}>
                  <Checkbox checked={onYellow} onCheckedChange={(on) => setYellow(on)} />
                  {t("motion.yellow")}
                </label>
                <div className="flex items-center gap-1.5" role="radiogroup" aria-label={t("motion.paintColor")} title={t("motion.paintColor")}>
                  {PAINTS.map((paint) => (
                    <button
                      key={paint}
                      type="button"
                      role="radio"
                      aria-checked={paint === settings.paint}
                      aria-label={paint}
                      className="size-5 rounded-full ring-offset-2 ring-offset-background outline-none aria-checked:ring-2 aria-checked:ring-foreground focus-visible:ring-2 focus-visible:ring-ring"
                      style={{ background: paint }}
                      onClick={() => updateSettings({ paint })}
                    />
                  ))}
                </div>
              </>
            )}
            <Button
              variant="outline"
              size="sm"
              aria-pressed={settings.motionGuide}
              onClick={() => updateSettings({ motionGuide: !settings.motionGuide })}
            >
              <CircleHelp /> {t("motion.guide.open")}
            </Button>
            <ZoomTools view={view} hint={mode === "eyes"} />
          </div>
        )}
        <div className="flex min-h-0 flex-1">
          {motion && settings.motionGuide && showing !== "moving" && (
            <MotionGuide
              mode={mode}
              paint={settings.paint}
              current={grabbed}
              canFind={canFind}
              onClose={() => updateSettings({ motionGuide: false })}
            />
          )}
          <div className="relative min-w-0 flex-1 bg-neutral-800">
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
              background={onYellow ? CHECK_COLOR : cssColor(overview?.background ?? [21, 33, 31])}
              brush={brushing ? { radius: usable(radius, zoom), erase, color: settings.paint } : undefined}
              onBrushSize={onBrushSize}
              onZoom={setZoom}
              overlay={overlay}
              onPress={onPress}
              onDrag={onDrag}
              onRelease={onRelease}
            />
          </div>
        </div>
      </section>
      <aside className="flex w-80 shrink-0 flex-col border-l">
        <div className="min-h-0 flex-1 space-y-6 overflow-y-auto p-4">
          {selected && (
            <section className="space-y-2">
              {heading(
                "on",
                motion !== null,
                (on) => {
                  if (wish) setMotion({ ...wish, on });
                  else void setUp();
                  if (on) work("body");
                },
                motion ? "hint" : "offHint",
              )}
              {motion && canFind && (
                <Button variant="outline" size="sm" disabled={busy} onClick={() => void findAgain()}>
                  <WandSparkles /> {t(`motion.find.${mode}`)}
                </Button>
              )}
              {motion && targets.length > 0 && (
                <div className="flex items-center gap-1">
                  <Button variant="outline" size="sm" disabled={busy || !canCopy} onClick={() => setCopying(true)}>
                    <Copy /> {t(`motion.copy.${mode}`)}
                  </Button>
                  <Info text={t("motion.copyHint")} />
                </div>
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
              <h2 className="flex items-center gap-1 text-sm font-medium">
                {t("motion.body")}
                <Info text={t("motion.bodyHint")} />
              </h2>
              {(["sway", "legs", "breathing"] as const).map((part) => (
                <section key={part} className="space-y-3">
                  {heading(part, motion[part].strength > 0, (on) =>
                    setMotion({ ...motion, [part]: { ...motion[part], strength: on ? 1 : 0 } }),
                  )}
                  {motion[part].strength > 0 &&
                    sliders(motion[part], (to) => setMotion({ ...motion, [part]: { ...motion[part], ...to } }))}
                </section>
              ))}
              {(motion.sway.strength > 0 || motion.legs.strength > 0 || motion.breathing.strength > 0) && (
                <section className="space-y-3">
                  <h2 className="flex items-center gap-1 text-sm font-medium">
                    {t("motion.rhythm")}
                    <Info text={t("motion.rhythmHint")} />
                  </h2>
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
                </section>
              )}
              <section className="space-y-3">
                {heading("blink", motion.eyes.length > 0, (on) => setEyes(on ? 2 : 0), "eyesHint")}
                {motion.eyes.length > 0 && (
                  <>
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
                {heading("hairMoves", motion.hair !== null, setHair, "hairHint")}
                {motion.hair && (
                  <>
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
          {canTakeBack && (
            <Button variant="outline" disabled={busy || changed} onClick={() => void takeCopyBack()}>
              <Undo2 /> {t("copy.takeBack")}
            </Button>
          )}
        </div>
      </aside>
      {copying && (
        <CopyDialog
          title={t(`motion.copyTitle.${mode}`)}
          character={selected?.item.character ?? ""}
          text={t("motion.copyText", { name: selected?.item.version })}
          targets={targets}
          unsaved={changed}
          revision={saves}
          onCancel={() => setCopying(false)}
          onCopy={(keys) => void copyTo(keys)}
        />
      )}
    </div>
  );
}
