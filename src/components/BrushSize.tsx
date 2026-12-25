import { useTranslation } from "react-i18next";
import { partToSize, sizeToPart } from "@/lib/brush";
import { Info } from "@/components/Info";
import { Slider } from "@/shadcn/ui/slider";

interface BrushSizeProps {
  /** On the screen. */
  radius: number;
  onRadius: (radius: number) => void;
  /** How large the picture is shown: a brush is never smaller than one pixel of it. */
  zoom: number;
  hint: string;
}

export function BrushSize({ radius, onRadius, zoom, hint }: BrushSizeProps) {
  const { t } = useTranslation();
  return (
    <div className="flex items-center gap-2">
      {t("tools.brush")}
      <div className="w-20">
        <Slider
          aria-label={t("tools.brush")}
          min={0}
          max={100}
          value={[Math.round(sizeToPart(radius, zoom) * 100)]}
          onValueChange={(v) => onRadius(partToSize((typeof v === "number" ? v : v[0]) / 100, zoom))}
        />
      </div>
      <Info text={hint} below />
    </div>
  );
}
