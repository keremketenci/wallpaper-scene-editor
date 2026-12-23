import { Autocomplete } from "@base-ui/react/autocomplete";
import { ChevronDownIcon } from "lucide-react";
import { Input } from "@/shadcn/ui/input";

interface NameFieldProps {
  label: string;
  value: string;
  /** Names already in use; anything else can be typed too. */
  known: string[];
  onChange: (value: string) => void;
}

/** Text field with a list of the names already in use. */
export function NameField({ label, value, known, onChange }: NameFieldProps) {
  return (
    <Autocomplete.Root items={known} mode="none" value={value} onValueChange={onChange} openOnInputClick>
      <label className="grid grid-cols-[5.5rem_1fr] items-center gap-2 text-sm">
        {label}
        <span className="relative">
          <Autocomplete.Input render={<Input className="pr-8" />} />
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
          <Autocomplete.Popup className="max-h-(--available-height) w-(--anchor-width) overflow-y-auto rounded-lg bg-popover p-1 text-sm text-popover-foreground shadow-md ring-1 ring-foreground/10 data-empty:hidden">
            <Autocomplete.List>
              {(name: string) => (
                <Autocomplete.Item
                  key={name}
                  value={name}
                  className="cursor-default rounded-md px-1.5 py-1 outline-none select-none data-highlighted:bg-accent data-highlighted:text-accent-foreground"
                >
                  {name}
                </Autocomplete.Item>
              )}
            </Autocomplete.List>
          </Autocomplete.Popup>
        </Autocomplete.Positioner>
      </Autocomplete.Portal>
    </Autocomplete.Root>
  );
}
