import { useState, type PointerEvent, type ReactNode } from "react";
import { Check, Copy, Pipette } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { Color } from "@/lib/backend";
import { cssColor, fromHsv, hexColor, parseColor, toHsv, type Hsv } from "@/lib/color";
import { Button } from "@/shadcn/ui/button";
import { Input } from "@/shadcn/ui/input";

interface ColorFieldProps {
  color: Color;
  disabled?: boolean;
  onColor: (color: Color) => void;
}

/** Not in the types of TypeScript yet. */
type EyeDropper = new () => { open: () => Promise<{ sRGBHex: string }> };

/**
 * Picks a color with the mouse, or as text. Used instead of the color field of the browser, whose
 * window does not copy and paste.
 */
export function ColorField({ color, disabled, onColor }: ColorFieldProps) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const EyeDropper = (window as { EyeDropper?: EyeDropper }).EyeDropper;

  const pickFromScreen = async () => {
    if (!EyeDropper) return;
    try {
      const picked = parseColor((await new EyeDropper().open()).sRGBHex);
      if (picked) onColor(picked);
    } catch {
      // Cancelled with Escape
    }
  };

  return (
    <div className="space-y-2">
      <div className="flex gap-2">
        <button
          type="button"
          aria-label={t("color.choose")}
          title={t("color.choose")}
          aria-expanded={open}
          disabled={disabled}
          className="h-8 flex-1 rounded-lg border"
          style={{ background: cssColor(color) }}
          onClick={() => setOpen(!open)}
        />
        {EyeDropper && (
          <Button
            variant="outline"
            size="icon"
            aria-label={t("color.fromScreen")}
            title={t("color.fromScreen")}
            disabled={disabled}
            onClick={() => void pickFromScreen()}
          >
            <Pipette />
          </Button>
        )}
      </div>
      {open && <Area color={color} disabled={disabled} onColor={onColor} />}
      <TextField name="HEX" value={hexColor(color)} disabled={disabled} onColor={onColor} />
      <TextField name="RGB" value={color.join(", ")} disabled={disabled} onColor={onColor} />
    </div>
  );
}

interface TextFieldProps {
  name: string;
  value: string;
  disabled?: boolean;
  onColor: (color: Color) => void;
}

/** Takes a color in any of the usual ways of writing it. */
function TextField({ name, value, disabled, onColor }: TextFieldProps) {
  const { t } = useTranslation();
  /** What is being typed, until the field is left. */
  const [typed, setTyped] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  const copy = async () => {
    await navigator.clipboard.writeText(value);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  return (
    <div className="flex items-center gap-2">
      <span className="w-8 shrink-0 text-xs text-muted-foreground">{name}</span>
      <Input
        aria-label={name}
        className="font-mono"
        spellCheck={false}
        value={typed ?? value}
        disabled={disabled}
        onChange={(e) => {
          setTyped(e.target.value);
          const color = parseColor(e.target.value);
          if (color) onColor(color);
        }}
        onPaste={(e) => {
          // A whole color replaces the old one, whatever part of it is selected
          const color = parseColor(e.clipboardData.getData("text"));
          if (!color) return;
          e.preventDefault();
          setTyped(null);
          onColor(color);
        }}
        onBlur={() => setTyped(null)}
      />
      <Button
        variant="outline"
        size="icon"
        aria-label={t("color.copy", { name })}
        title={t("color.copy", { name })}
        onClick={() => void copy()}
      >
        {copied ? <Check /> : <Copy />}
      </Button>
    </div>
  );
}

/** Saturation and brightness as an area, the hue below it. */
function Area({ color, disabled, onColor }: ColorFieldProps) {
  const { t } = useTranslation();
  // Kept here, because gray and black have no hue of their own
  const [last, setLast] = useState<Hsv>(() => toHsv(color));
  const hsv = String(fromHsv(last)) === String(color) ? last : toHsv(color);
  const [hue, saturation, brightness] = hsv;
  const pick = (next: Hsv) => {
    if (disabled) return;
    setLast(next);
    onColor(fromHsv(next));
  };
  return (
    <div className="space-y-2">
      <Drag
        label={t("color.area")}
        className="h-32 cursor-crosshair"
        background={`linear-gradient(to top, black, transparent), linear-gradient(to right, white, hsl(${hue} 100% 50%))`}
        x={saturation}
        y={1 - brightness}
        onDrag={(x, y) => pick([hue, x, 1 - y])}
      />
      <Drag
        label={t("color.hue")}
        className="h-4 cursor-ew-resize"
        background="linear-gradient(to right, red, yellow, lime, cyan, blue, magenta, red)"
        x={hue / 360}
        y={0.5}
        onDrag={(x) => pick([Math.min(x * 360, 359.9), saturation, brightness])}
      />
    </div>
  );
}

interface DragProps {
  label: string;
  className: string;
  background: string;
  /** Position of the ring, 0 to 1. */
  x: number;
  y: number;
  onDrag: (x: number, y: number) => void;
}

function Drag({ label, className, background, x, y, onDrag }: DragProps): ReactNode {
  const drag = (e: PointerEvent<HTMLDivElement>) => {
    const box = e.currentTarget.getBoundingClientRect();
    const part = (n: number) => Math.min(1, Math.max(0, n));
    onDrag(part((e.clientX - box.left) / box.width), part((e.clientY - box.top) / box.height));
  };
  return (
    <div
      aria-label={label}
      className={`relative touch-none rounded-lg ${className}`}
      style={{ background }}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        drag(e);
      }}
      onPointerMove={(e) => e.buttons & 1 && drag(e)}
    >
      <span
        className="pointer-events-none absolute size-4 -translate-1/2 rounded-full border-2 border-white shadow-[0_0_0_1px_black]"
        style={{ left: `${x * 100}%`, top: `${y * 100}%` }}
      />
    </div>
  );
}
