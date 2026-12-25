import { Move, Plus, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Info } from "@/components/Info";
import type { Accessory } from "@/lib/backend";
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
  onAdd: () => void;
}

/** What a version wears: whether at first, its name, and where it is. */
export function AccessoryList({ accessories, moving, disabled, onChange, onMove, onAdd }: AccessoryListProps) {
  const { t } = useTranslation();
  const change = (id: number, part: Partial<Accessory>) =>
    onChange(accessories.map((a) => (a.id === id ? { ...a, ...part } : a)));
  return (
    <section className="space-y-2">
      <h2 className="flex items-center gap-1 text-sm font-medium">
        {t("accessories.title")}
        <Info text={t("accessories.hint")} />
      </h2>
      {accessories.map((a) => (
        <div key={a.id} className="space-y-2.5 rounded-lg border p-2">
          <div className="flex items-center gap-2">
            <Switch
              checked={a.on}
              disabled={disabled}
              aria-label={t("accessories.wear", { name: a.name })}
              title={t("accessories.on")}
              onCheckedChange={(on) => change(a.id, { on })}
            />
            <Input
              className="h-8 min-w-0 flex-1"
              value={a.name}
              maxLength={LONGEST_NAME}
              disabled={disabled}
              aria-label={t("accessories.name")}
              onChange={(e) => change(a.id, { name: e.target.value })}
            />
            <Button
              variant={moving === a.id ? "default" : "ghost"}
              size="icon-sm"
              title={t("accessories.move")}
              aria-pressed={moving === a.id}
              disabled={disabled}
              onClick={() => onMove(moving === a.id ? null : a.id)}
            >
              <Move />
            </Button>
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
      <Button variant="outline" className="w-full" disabled={disabled} onClick={onAdd}>
        <Plus /> {t("accessories.add")}
      </Button>
    </section>
  );
}
