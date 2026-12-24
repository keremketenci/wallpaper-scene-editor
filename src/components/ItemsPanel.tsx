import { useEffect, useRef } from "react";
import { Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Info } from "@/components/Info";
import type { Cut, Item } from "@/lib/backend";
import { SPRITES, type useItems } from "@/lib/items";
import { Button } from "@/shadcn/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/shadcn/ui/select";
import { Slider } from "@/shadcn/ui/slider";

interface ItemsPanelProps {
  items: ReturnType<typeof useItems>;
  cut: Cut;
  /** The wallpaper has cigarette smoke. */
  smoke: boolean;
  disabled: boolean;
  /** Something was added and now has to be put in its place. */
  onAdded: () => void;
}

/** Degrees from -180 to 180, up is positive. */
const upwards = (angle: number) => Math.round(((((180 - angle) % 360) + 360) % 360) - 180);

/** Adds things such as a cigarette to a character. One at a time for now. */
export function ItemsPanel({ items, cut, smoke, disabled, onAdded }: ItemsPanelProps) {
  const { t } = useTranslation();
  const item = items.items.find((i) => SPRITES[i.kind]);
  const card = useRef<HTMLDivElement>(null);
  const shown = item !== undefined || items.inPicture;
  useEffect(() => {
    if (shown) card.current?.scrollIntoView({ block: "nearest" });
  }, [shown]);
  const kinds = [...Object.keys(SPRITES), ...(smoke ? ["smoke"] : [])];

  if (!shown) {
    return (
      <Select
        value={null}
        disabled={disabled}
        onValueChange={(kind: string | null) => {
          if (!kind) return;
          if (kind === "smoke") items.addSmoke();
          else items.add(kind, cut);
          onAdded();
        }}
      >
        <SelectTrigger className="w-full" aria-label={t("items.add")}>
          <SelectValue>{() => t("items.add")}</SelectValue>
        </SelectTrigger>
        <SelectContent>
          {kinds.map((kind) => (
            <SelectItem key={kind} value={kind}>
              {t(`items.${kind}`)}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    );
  }

  const kind = item?.kind ?? "smoke";
  const sliders: { name: string; value: number; min: number; max: number; step: number; change: (v: number) => Partial<Item> }[] =
    item
      ? [
          {
            name: "size",
            value: item.length,
            min: Math.round(cut.height * 0.01),
            max: Math.round(cut.height * 0.3),
            step: 1,
            change: (length) => ({ length }),
          },
          { name: "angle", value: upwards(item.angle), min: -180, max: 180, step: 1, change: (v) => ({ angle: -v }) },
          { name: "thickness", value: item.thickness, min: 0.4, max: 2.5, step: 0.05, change: (thickness) => ({ thickness }) },
        ]
      : [];
  return (
    <div ref={card} className="space-y-2.5 rounded-lg border p-3">
      <div className="flex items-center justify-between gap-2 text-sm font-medium">
        <span className="flex items-center gap-1">
          {t(`items.${kind}`)}
          <Info text={t(`items.${kind}Hint`)} />
        </span>
        <Button variant="ghost" size="icon-sm" title={t("items.remove")} disabled={disabled} onClick={items.clear}>
          <Trash2 />
        </Button>
      </div>
      {sliders.map(({ name, value, min, max, step, change }) => (
        <div key={name} className="flex items-center gap-3 text-sm">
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
  );
}
