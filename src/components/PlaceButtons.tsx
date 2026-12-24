import { useTranslation } from "react-i18next";
import type { Place } from "@/lib/backend";
import { centered, GRID, zoomed } from "@/lib/screen";
import { useSettings } from "@/settings/SettingsContext";
import { Button } from "@/shadcn/ui/button";
import { Checkbox } from "@/shadcn/ui/checkbox";
import { Slider } from "@/shadcn/ui/slider";

interface PlaceButtonsProps {
  place: Place | null;
  width: number;
  /** Column of the centre of visual mass. */
  center: number;
  onPlace: (place: Place) => void;
  onReset: () => void;
}

export function PlaceButtons({ place, width, center, onPlace, onReset }: PlaceButtonsProps) {
  const { t } = useTranslation();
  const actions = [
    { name: "smaller", run: (p: Place) => onPlace(zoomed(p, 1 / 1.05)) },
    { name: "bigger", run: (p: Place) => onPlace(zoomed(p, 1.05)) },
    { name: "center", run: (p: Place) => onPlace(centered(p, width, center)) },
    { name: "reset", run: onReset },
  ];
  return (
    <div className="space-y-2">
      <p className="text-xs text-muted-foreground">{t("place.hint")}</p>
      <div className="grid grid-cols-4 gap-1.5">
        {actions.map(({ name, run }) => (
          <Button key={name} variant="outline" size="sm" disabled={!place} onClick={() => place && run(place)}>
            {t(`place.${name}`)}
          </Button>
        ))}
      </div>
      <GridSettings />
    </div>
  );
}

/** Whether there is a grid, and how many squares it has. The same everywhere in the program. */
export function GridSettings() {
  const { t } = useTranslation();
  const { settings, updateSettings } = useSettings();
  return (
    <>
      <label className="flex items-center gap-2 text-sm">
        <Checkbox checked={settings.grid} onCheckedChange={(grid) => updateSettings({ grid })} />
        {t("place.grid")}
      </label>
      {settings.grid && (
        <div className="flex items-center gap-3 text-sm">
          <span className="shrink-0">{t("place.squares")}</span>
          <Slider
            aria-label={t("place.squares")}
            min={GRID.min}
            max={GRID.max}
            step={GRID.step}
            value={[settings.gridColumns]}
            onValueChange={(v) => updateSettings({ gridColumns: typeof v === "number" ? v : v[0] })}
          />
          <span className="w-5 shrink-0 text-right tabular-nums">{settings.gridColumns}</span>
        </div>
      )}
    </>
  );
}
