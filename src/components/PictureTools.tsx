import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { Maximize, Undo2, ZoomIn, ZoomOut } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { Before, PictureViewHandle } from "@/components/PictureView";
import type { Background, Cut, Point, Stroke } from "@/lib/backend";
import { BRUSH, isTyping, resized, RESTORES, useBrushKeys } from "@/lib/brush";
import type { Retouched } from "@/lib/retouch";
import { ORIGINALS, type Original } from "@/lib/settings";
import { useSettings } from "@/settings/SettingsContext";
import { Info } from "@/components/Info";
import { Button } from "@/shadcn/ui/button";
import { Checkbox } from "@/shadcn/ui/checkbox";
import { Slider } from "@/shadcn/ui/slider";
import { ToggleGroup, ToggleGroupItem } from "@/shadcn/ui/toggle-group";

type View = RefObject<PictureViewHandle | null>;

const single = (v: number | readonly number[]) => (typeof v === "number" ? v : v[0]);

/** Cleaning a cutout by hand: the lines drawn so far and what a PictureView needs to draw more. */
export function useBrush(
  result: { cut: Cut; retouched: Retouched } | null,
  locked: boolean,
  view: View,
  /** The brush can be used now. */
  active: boolean,
  /** The page; keys only count while it is on the screen. */
  page: RefObject<HTMLElement | null>,
) {
  const [strokes, setStrokes] = useState<Stroke[]>([]);
  const [erase, setErase] = useState(true);
  const [radius, setRadius] = useState(14);
  const line = useRef<Stroke | null>(null);
  const onBrushSize = (larger: boolean) => setRadius((r) => resized(r, larger));
  useBrushKeys(page, active ? { onSize: onBrushSize, onErase: setErase } : null);

  const undo = useCallback(() => {
    if (line.current) return;
    setStrokes((old) => {
      const next = old.slice(0, -1);
      result?.retouched.redraw(next);
      return next;
    });
  }, [result]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.key.toLowerCase() !== "z" || isTyping(e)) return;
      if (!page.current?.getClientRects().length) return;
      // The browser would take back the last typed name, even outside of its field
      e.preventDefault();
      if (result && !locked) undo();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [undo, result, locked, page]);

  const toSource = ([x, y]: Point): Point => {
    const { crop, factor } = result!.cut;
    return [crop[0] + x / factor, crop[1] + y / factor];
  };

  return {
    strokes,
    clear: () => setStrokes([]),
    undo,
    erase,
    setErase,
    radius,
    setRadius,
    locked,
    /** For the PictureView. */
    drawing: {
      brush: { radius, erase, color: RESTORES },
      onBrushSize,
      onPress: (point: Point, zoom: number) => {
        if (locked || !result) return;
        line.current = { erase, radius: radius / zoom / result.cut.factor, points: [toSource(point)] };
        result.retouched.draw(line.current, line.current.points);
        view.current?.redraw();
      },
      onDrag: (point: Point) => {
        if (!line.current || !result) return;
        line.current.points.push(toSource(point));
        result.retouched.draw(line.current, line.current.points.slice(-2));
        view.current?.redraw();
      },
      onRelease: () => {
        const done = line.current;
        line.current = null;
        if (done) setStrokes((old) => [...old, done]);
      },
    },
  };
}

/** The original for the PictureView, as chosen in the BrushTools. */
export function useOriginal(retouched: Retouched | undefined): Before | undefined {
  const { t } = useTranslation();
  const where = useSettings().settings.original;
  if (!retouched || where === "off") return undefined;
  return { image: retouched.original, where, names: [t("tools.original"), t("tools.result")] };
}

export function BrushTools({ brush }: { brush: ReturnType<typeof useBrush> }) {
  const { t } = useTranslation();
  const { settings, updateSettings } = useSettings();
  return (
    <>
      <ToggleGroup
        variant="outline"
        size="sm"
        spacing={0}
        value={[brush.erase ? "erase" : "restore"]}
        onValueChange={([next]) => next && brush.setErase(next === "erase")}
      >
        <ToggleGroupItem value="erase">{t("tools.erase")}</ToggleGroupItem>
        <ToggleGroupItem value="restore">{t("tools.restore")}</ToggleGroupItem>
      </ToggleGroup>
      <div className="flex items-center gap-2">
        {t("tools.brush")}
        <div className="w-20">
          <Slider
            aria-label={t("tools.brush")}
            min={BRUSH.min}
            max={BRUSH.max}
            value={[brush.radius]}
            onValueChange={(v) => brush.setRadius(single(v))}
          />
        </div>
        <Info text={t("tools.brushHint")} below />
      </div>
      <Button
        variant="outline"
        size="sm"
        disabled={brush.locked || !brush.strokes.length}
        onClick={brush.undo}
      >
        <Undo2 /> {t("tools.undo")}
      </Button>
      <div className="flex items-center gap-2">
        {t("tools.original")}
        <ToggleGroup
          variant="outline"
          size="sm"
          spacing={0}
          value={[settings.original]}
          onValueChange={([next]) => next && updateSettings({ original: next as Original })}
        >
          {ORIGINALS.map((where) => (
            <ToggleGroupItem key={where} value={where} title={t(`tools.originalHint.${where}`)}>
              {t(`tools.${where}`)}
            </ToggleGroupItem>
          ))}
        </ToggleGroup>
      </div>
    </>
  );
}

export function ZoomTools({ view, hint }: { view: View; hint: boolean }) {
  const { t } = useTranslation();
  return (
    <div className="ml-auto flex items-center gap-1" title={t("tools.zoomHint")}>
      {hint && <span className="mr-1 text-xs text-muted-foreground">{t("tools.zoomHint")}</span>}
      <Button variant="ghost" size="icon-sm" title={t("tools.zoomOut")} onClick={() => view.current?.zoom(1 / 1.5)}>
        <ZoomOut />
      </Button>
      <Button variant="ghost" size="icon-sm" title={t("tools.zoomIn")} onClick={() => view.current?.zoom(1.5)}>
        <ZoomIn />
      </Button>
      <Button variant="ghost" size="icon-sm" title={t("tools.fit")} onClick={() => view.current?.fit()}>
        <Maximize />
      </Button>
    </div>
  );
}

interface BackgroundToolsProps {
  background: Background;
  checkColor: boolean;
  onCheckColor: (on: boolean) => void;
  limit: number;
  shadow: boolean;
  disabled: boolean;
  /** While the slider moves. */
  onLimit: (limit: number) => void;
  /** Remove the background again with these. */
  onCut: (change: { limit?: number; shadow?: boolean }) => void;
}

export function BackgroundTools(props: BackgroundToolsProps) {
  const { t } = useTranslation();
  const { background, checkColor, limit, shadow, disabled, onCheckColor, onLimit, onCut } = props;
  return (
    <>
      <label className="flex items-center gap-2 text-sm">
        <Checkbox checked={checkColor} onCheckedChange={(checked) => onCheckColor(checked)} />
        {t("tools.checkColor")}
      </label>
      {(background === "green" || background === "flat") && (
        <div className="space-y-3 pt-1 text-sm">
          <div>{t("tools.strength")}</div>
          <Slider
            aria-label={t("tools.strength")}
            min={10}
            max={130}
            value={[limit]}
            disabled={disabled}
            onValueChange={(v) => onLimit(single(v))}
            onValueCommitted={(v) => onCut({ limit: single(v) })}
          />
          <div className="flex justify-between text-xs text-muted-foreground">
            <span>{t("tools.less")}</span>
            <span>{t("tools.more")}</span>
          </div>
        </div>
      )}
      {background === "green" && (
        <label className="flex items-center gap-2 text-sm">
          <Checkbox
            checked={shadow}
            disabled={disabled}
            onCheckedChange={(checked) => onCut({ shadow: checked })}
          />
          {t("tools.shadow")}
        </label>
      )}
    </>
  );
}
