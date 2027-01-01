import { useState, type ReactNode } from "react";
import { ArrowDown, ArrowUp, Copy, Move, Paintbrush, Plus, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { ColorField } from "@/components/ColorField";
import { Info } from "@/components/Info";
import { inOrder, restacked } from "@/lib/accessories";
import type { Accessory } from "@/lib/backend";
import { cssColor } from "@/lib/color";
import { LONGEST_NAME } from "@/lib/names";
import { Button } from "@/shadcn/ui/button";
import { Input } from "@/shadcn/ui/input";
import { Slider } from "@/shadcn/ui/slider";
import { Switch } from "@/shadcn/ui/switch";

interface AccessoryListProps {
  accessories: Accessory[];
  /** The one that is moved with the mouse. */
  moving: number | null;
  disabled: boolean;
  onChange: (accessories: Accessory[]) => void;
  onMove: (id: number | null) => void;
  /** To change what belongs to it. */
  onPaint: (id: number) => void;
  /** To put it on other versions, too. Missing if there are none. */
  onCopy?: (id: number) => void;
  onAdd: () => void;
  /** The cigarette, which looks the same but works in another way. */
  children?: ReactNode;
}

/** What a version wears: whether at first, its name, its color, and where it is. */
export function AccessoryList(props: AccessoryListProps) {
  const { accessories, moving, disabled, onChange, onMove, onPaint, onCopy, onAdd, children } = props;
  const { t } = useTranslation();
  /** The one whose color is shown. */
  const [coloring, setColoring] = useState<number | null>(null);
  const change = (id: number, part: Partial<Accessory>) =>
    onChange(accessories.map((a) => (a.id === id ? { ...a, ...part } : a)));
  // The one over all others first. Those that only change a color have no place among them
  const stack = inOrder(accessories).reverse();
  const shown = [...stack, ...accessories.filter((a) => a.fixed)];
  return (
    <section className="space-y-2">
      <h2 className="flex items-center gap-1 text-sm font-medium">
        {t("accessories.title")}
        <Info text={t("accessories.hint")} />
      </h2>
      {shown.map((a) => (
        <div key={a.id} className="space-y-2.5 rounded-lg border p-2">
          <div className="flex items-center gap-2">
            {!a.fixed && (
              <Switch
                checked={a.on}
                disabled={disabled}
                aria-label={t("accessories.wear", { name: a.name })}
                title={t("accessories.on")}
                onCheckedChange={(on) => change(a.id, { on })}
              />
            )}
            <Input
              className="h-8 min-w-0 flex-1"
              value={a.name}
              maxLength={LONGEST_NAME}
              disabled={disabled}
              aria-label={t("accessories.name")}
              onChange={(e) => change(a.id, { name: e.target.value })}
            />
            {a.paint && (
              <button
                type="button"
                className="size-6 shrink-0 rounded-full border-2 outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50"
                style={{ background: cssColor(a.paint.color) }}
                title={t("accessories.color")}
                aria-label={t("accessories.color")}
                aria-expanded={coloring === a.id}
                disabled={disabled}
                onClick={() => setColoring(coloring === a.id ? null : a.id)}
              />
            )}
            <Button
              variant="ghost"
              size="icon-sm"
              title={t("items.remove")}
              disabled={disabled}
              onClick={() => {
                if (moving === a.id) onMove(null);
                onChange(accessories.filter((other) => other.id !== a.id));
              }}
            >
              <Trash2 />
            </Button>
          </div>
          <div className="flex gap-1.5">
            {/* Older versions of this program could add those with another color, it cannot be made again */}
            {!a.paint && (
              <Button
                variant="outline"
                size="sm"
                className="flex-1"
                title={t("accessories.repaintHint")}
                disabled={disabled}
                onClick={() => onPaint(a.id)}
              >
                <Paintbrush /> {t("accessories.repaint")}
              </Button>
            )}
            {!a.fixed && (
              <Button
                variant={moving === a.id ? "default" : "outline"}
                size="sm"
                className="flex-1"
                aria-pressed={moving === a.id}
                disabled={disabled}
                onClick={() => onMove(moving === a.id ? null : a.id)}
              >
                <Move /> {t("accessories.move")}
              </Button>
            )}
            {!a.fixed && stack.length > 1 && (
              <div className="flex shrink-0">
                <Button
                  variant="ghost"
                  size="icon-sm"
                  title={t("accessories.forward")}
                  aria-label={t("accessories.forward")}
                  disabled={disabled || a === stack[0]}
                  onClick={() => onChange(restacked(accessories, a.id, 1))}
                >
                  <ArrowUp />
                </Button>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  title={t("accessories.backward")}
                  aria-label={t("accessories.backward")}
                  disabled={disabled || a === stack[stack.length - 1]}
                  onClick={() => onChange(restacked(accessories, a.id, -1))}
                >
                  <ArrowDown />
                </Button>
              </div>
            )}
          </div>
          {onCopy && !a.fixed && !a.paint && (
            <Button
              variant="outline"
              size="sm"
              className="w-full"
              title={t("accessories.copyHint")}
              disabled={disabled}
              onClick={() => onCopy(a.id)}
            >
              <Copy /> {t("accessories.copy")}
            </Button>
          )}
          {a.paint && coloring === a.id && (
            <div className="space-y-2 px-1">
              <ColorField
                color={a.paint.color}
                disabled={disabled}
                onColor={(color) => change(a.id, { paint: { ...a.paint!, color } })}
              />
              <Button
                variant="outline"
                size="sm"
                className="w-full"
                disabled={disabled || a.paint.color.every((n, i) => n === a.paint!.own[i])}
                onClick={() => change(a.id, { paint: { ...a.paint!, color: a.paint!.own } })}
              >
                {t("accessories.ownColor")}
              </Button>
            </div>
          )}
          {moving === a.id && (
            <div className="space-y-2 px-1 text-sm">
              <p className="text-xs text-muted-foreground">{t("accessories.moveHint")}</p>
              <div className="flex items-center gap-3">
                <span className="w-14 shrink-0">{t("items.size")}</span>
                <Slider
                  aria-label={t("items.size")}
                  min={0.3}
                  max={2.5}
                  step={0.01}
                  value={[a.scale]}
                  disabled={disabled}
                  onValueChange={(v) => change(a.id, { scale: typeof v === "number" ? v : v[0] })}
                />
              </div>
              <Button
                variant="outline"
                size="sm"
                className="w-full"
                disabled={disabled || (a.scale === 1 && a.moved[0] === 0 && a.moved[1] === 0)}
                onClick={() => change(a.id, { moved: [0, 0], scale: 1 })}
              >
                {t("accessories.reset")}
              </Button>
            </div>
          )}
        </div>
      ))}
      {children}
      <Button variant="outline" className="w-full" disabled={disabled} onClick={onAdd}>
        <Plus /> {t("accessories.add")}
      </Button>
    </section>
  );
}
