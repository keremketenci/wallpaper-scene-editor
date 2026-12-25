import { useState } from "react";
import { Autocomplete } from "@base-ui/react/autocomplete";
import { ChevronDownIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { LONGEST_NAME, slug } from "@/lib/names";
import { Input } from "@/shadcn/ui/input";
import { Switch } from "@/shadcn/ui/switch";

interface NameFieldProps {
  label: string;
  value: string;
  /** Names already in use; anything else can be typed too. */
  known: string[];
  /** More names, listed while a switch below the others is on. `on`: it is at first. */
  more?: { label: string; names: string[]; on?: boolean };
  /** Folder names (`slug`) that are listed but cannot be chosen: they exist already. */
  taken?: string[];
  disabled?: boolean;
  onChange: (value: string) => void;
}

/** Text field with a list of the names already in use. */
export function NameField({ label, value, known, more, taken, disabled, onChange }: NameFieldProps) {
  const { t } = useTranslation();
  const [all, setAll] = useState(more?.on ?? false);
  const extra = more?.names ?? [];
  const names = all ? [...known, ...extra] : known;
  return (
    <Autocomplete.Root items={names} mode="none" value={value} onValueChange={onChange} disabled={disabled} openOnInputClick>
      <label className="grid grid-cols-[5.5rem_1fr] items-center gap-2 text-sm">
        {label}
        <span className="relative">
          <Autocomplete.Input render={<Input className="pr-8" maxLength={LONGEST_NAME} />} />
          <Autocomplete.Trigger
            aria-label={label}
            className="absolute inset-y-0 right-0 flex w-8 items-center justify-center text-muted-foreground"
          >
            <ChevronDownIcon className="size-4" />
          </Autocomplete.Trigger>
        </span>
      </label>
      <Autocomplete.Portal>
        <Autocomplete.Positioner className="isolate z-50 outline-none" sideOffset={4}>
          <Autocomplete.Popup
            className={`flex max-h-(--available-height) w-(--anchor-width) flex-col rounded-lg bg-popover text-sm text-popover-foreground shadow-md ring-1 ring-foreground/10 ${extra.length ? "" : "data-empty:hidden"}`}
          >
            <Autocomplete.List className="min-h-0 overflow-y-auto p-1 empty:hidden">
              {(name: string) => (
                <Autocomplete.Item
                  key={name}
                  value={name}
                  disabled={taken?.includes(slug(name))}
                  className="flex cursor-default items-center justify-between gap-2 rounded-md px-1.5 py-1 outline-none select-none data-highlighted:bg-accent data-highlighted:text-accent-foreground data-disabled:text-muted-foreground/60 data-disabled:data-highlighted:bg-transparent"
                >
                  {name}
                  {taken?.includes(slug(name)) && <span className="shrink-0 text-xs">{t("add.taken")}</span>}
                </Autocomplete.Item>
              )}
            </Autocomplete.List>
            {more && extra.length > 0 && (
              // The text field keeps the focus, so the list stays open
              <label
                className="flex shrink-0 items-center justify-between gap-2 border-t px-2.5 py-2 text-xs text-muted-foreground select-none"
                onMouseDown={(e) => e.preventDefault()}
              >
                {more.label}
                <Switch size="sm" checked={all} onCheckedChange={setAll} />
              </label>
            )}
          </Autocomplete.Popup>
        </Autocomplete.Positioner>
      </Autocomplete.Portal>
    </Autocomplete.Root>
  );
}
