import { useRef } from "react";
import { Popover } from "@base-ui/react/popover";
import { Info as InfoIcon } from "lucide-react";
import { useTranslation } from "react-i18next";

/**
 * An "i" next to a heading. What it explains is shown while the mouse is on it, or after a click: left
 * of the heading, or below it.
 */
export function Info({ text, below = false }: { text: string; below?: boolean }) {
  const { t } = useTranslation();
  const button = useRef<HTMLButtonElement>(null);
  return (
    <Popover.Root>
      <Popover.Trigger
        ref={button}
        openOnHover
        delay={100}
        aria-label={t("info")}
        className="inline-flex size-6 shrink-0 items-center justify-center rounded-full text-muted-foreground outline-none hover:text-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50 data-popup-open:text-foreground"
      >
        <InfoIcon className="size-4" />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner
          anchor={() => button.current?.parentElement ?? null}
          side={below ? "bottom" : "left"}
          align="start"
          sideOffset={below ? 6 : 12}
          collisionPadding={8}
          className="isolate z-50"
        >
          <Popover.Popup className="w-72 rounded-lg bg-popover p-3 text-xs leading-relaxed text-popover-foreground shadow-md ring-1 ring-foreground/10 outline-none select-text">
            <Popover.Description>{text}</Popover.Description>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
