import { useEffect, useRef } from "react";
import { Cigarette, Copy, Move, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Info } from "@/components/Info";
import type { Item } from "@/lib/backend";
import { SPRITES, type useItems } from "@/lib/items";
import { Button } from "@/shadcn/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger } from "@/shadcn/ui/select";
import { Slider } from "@/shadcn/ui/slider";
import { Switch } from "@/shadcn/ui/switch";

interface CigaretteCardProps {
  items: ReturnType<typeof useItems>;
  /** The finished picture. */
  picture: { width: number; height: number; center: number };
  /** The wallpaper has cigarette smoke. */
  smoke: boolean;
  /** The picture was drawn with a cigarette that is a layer of its own in the wallpaper, so it stays. */
  cutOut?: boolean;
  /** It is moved with the mouse. */
  moving: boolean;
  disabled: boolean;
  onMove: (moving: boolean) => void;
  /** To put it on other versions, too. Missing if there are none. */
  onCopy?: () => void;
}

/** Degrees from -180 to 180, up is positive. */
const upwards = (angle: number) => Math.round(((((180 - angle) % 360) + 360) % 360) - 180);

/**
 * The cigarette of a character: whether it is shown at first, where it is, or adding one. It looks like an
 * accessory, but it needs no second picture and can go anywhere.
 */
export function CigaretteCard({ items, picture, smoke, cutOut = false, moving, disabled, onMove, onCopy }: CigaretteCardProps) {
  const { t } = useTranslation();
  const item = items.items.find((i) => SPRITES[i.kind]);
  const card = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (moving) card.current?.scrollIntoView({ block: "nearest" });
  }, [moving]);

  if (!item && !items.inPicture && !cutOut) {
    const add = (kind: string | null) => {
      if (!kind) return;
      if (kind === "smoke") items.addSmoke();
      else items.add(kind, picture);
      onMove(true);
    };
    return smoke ? (
      <Select value={null} disabled={disabled} onValueChange={add}>
        <SelectTrigger className="w-full" aria-label={t("items.add")}>
          <span className="flex flex-1 items-center justify-center gap-2 font-medium text-foreground">
            <Cigarette className="text-foreground" /> {t("items.add")}
          </span>
        </SelectTrigger>
        <SelectContent>
          {[...Object.keys(SPRITES), "smoke"].map((kind) => (
            <SelectItem key={kind} value={kind}>
              {t(`items.${kind}`)}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    ) : (
      <Button variant="outline" className="w-full" disabled={disabled} onClick={() => add("cigarette")}>
        <Cigarette /> {t("items.add")}
      </Button>
    );
  }

  const sliders: { name: string; value: number; min: number; max: number; step: number; change: (v: number) => Partial<Item> }[] =
    item
      ? [
          {
            name: "size",
            value: item.length,
            min: Math.round(picture.height * 0.01),
            max: Math.round(picture.height * 0.3),
            step: 1,
            change: (length) => ({ length }),
          },
          { name: "angle", value: upwards(item.angle), min: -180, max: 180, step: 1, change: (v) => ({ angle: -v }) },
          { name: "thickness", value: item.thickness, min: 0.4, max: 2.5, step: 0.05, change: (thickness) => ({ thickness }) },
        ]
      : [];
  return (
    <div ref={card} className="space-y-2.5 rounded-lg border p-2">
      <div className="flex min-h-8 items-center gap-2 text-sm">
        {item ? (
          <Switch
            checked={item.on}
            disabled={disabled}
            aria-label={t("accessories.wear", { name: t("items.cigarette") })}
            title={t("accessories.on")}
            onCheckedChange={(on) => {
              items.change({ on });
              // Nobody can move what is not there
              if (!on) onMove(false);
            }}
          />
        ) : (
          <Cigarette className="size-4 shrink-0" />
        )}
        <span className="flex min-w-0 flex-1 items-center gap-1 font-medium">
          {t(item ? "items.cigarette" : "items.drawn")}
          <Info text={t(item ? "items.cigaretteHint" : cutOut ? "items.cutOutHint" : "items.smokeHint")} />
        </span>
        {!cutOut && (
          <Button
            variant="ghost"
            size="icon-sm"
            title={t("items.remove")}
            disabled={disabled}
            onClick={() => {
              onMove(false);
              items.clear();
            }}
          >
            <Trash2 />
          </Button>
        )}
      </div>
      {(item || items.inPicture) && (
        <Button
          variant={moving ? "default" : "outline"}
          size="sm"
          className="w-full"
          aria-pressed={moving}
          disabled={disabled}
          onClick={() => {
            if (!moving && item && !item.on) items.change({ on: true });
            onMove(!moving);
          }}
        >
          <Move /> {t(item ? "items.move" : "items.moveSmoke")}
        </Button>
      )}
      {onCopy && item && !cutOut && (
        <Button
          variant="outline"
          size="sm"
          className="w-full"
          title={t("items.copyHint")}
          disabled={disabled}
          onClick={onCopy}
        >
          <Copy /> {t("accessories.copy")}
        </Button>
      )}
      {smoke && (items.inPicture || cutOut || item?.on) && (
        <div className="space-y-1.5 px-1 text-sm">
          <p className="flex items-center justify-between">
            <span className="flex items-center gap-1">
              {t("items.smokeOpacity")}
              <Info text={t("items.smokeOpacityHint")} />
            </span>
            <span className="text-muted-foreground tabular-nums">{Math.round(items.smoke * 100)}%</span>
          </p>
          <Slider
            aria-label={t("items.smokeOpacity")}
            min={5}
            max={100}
            step={5}
            value={[Math.round(items.smoke * 100)]}
            disabled={disabled}
            onValueChange={(v) => items.setSmoke((typeof v === "number" ? v : v[0]) / 100)}
          />
        </div>
      )}
      {moving && (
        <div className="space-y-2 px-1 text-sm">
          <p className="text-xs text-muted-foreground">{t(item ? "items.moveHint" : "items.moveSmokeHint")}</p>
          {sliders.map(({ name, value, min, max, step, change }) => (
            <div key={name} className="flex items-center gap-3">
              <span className="w-16 shrink-0">{t(`items.${name}`)}</span>
              <Slider
                aria-label={t(`items.${name}`)}
                min={min}
                max={max}
                step={step}
                value={[Math.min(max, Math.max(min, value))]}
                disabled={disabled}
                onValueChange={(v) => items.change(change(typeof v === "number" ? v : v[0]))}
              />
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
