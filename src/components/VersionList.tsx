import { useState } from "react";
import { ChevronRight, Star } from "lucide-react";
import { useTranslation } from "react-i18next";
import { pictureUrl, type Version } from "@/lib/backend";

/** Groups in the order of the list, which the backend already sorted. */
function group<T>(list: T[], key: (item: T) => string): [string, T[]][] {
  const groups = new Map<string, T[]>();
  for (const item of list) groups.set(key(item), [...(groups.get(key(item)) ?? []), item]);
  return [...groups];
}

/** A star: filled for the default character, empty for the version another one starts with. */
function Default({ text, filled = false }: { text: string; filled?: boolean }) {
  return (
    <span title={text} className="shrink-0">
      <Star className={`size-3.5 ${filled ? "fill-current text-amber-500" : "text-muted-foreground"}`} aria-label={text} />
    </span>
  );
}

interface VersionListProps {
  label: string;
  versions: Version[];
  /** Key of the version that is shown. */
  current?: string;
  disabled?: boolean;
  /** Counts up when a picture was changed, so the small ones are loaded again. */
  revision: number;
  onPick: (version: Version) => void;
}

/** The characters of the wallpaper. A click on one shows or hides its poses and versions. */
export function VersionList({ label, versions, current, disabled, revision, onPick }: VersionListProps) {
  const { t } = useTranslation();
  const [open, setOpen] = useState<string[]>([]);
  return (
    <nav className="w-72 shrink-0 overflow-y-auto border-r p-3" aria-label={label}>
      {group(versions, (v) => v.character).map(([character, all]) => {
        const isOpen = open.includes(character);
        const chosen = all.some((v) => v.key === current);
        return (
          <section key={character} className="mb-1">
            <button
              type="button"
              aria-expanded={isOpen}
              className="flex w-full items-center gap-1.5 rounded-md px-2 py-1.5 text-left text-sm font-semibold hover:bg-muted"
              onClick={() => setOpen(isOpen ? open.filter((c) => c !== character) : [...open, character])}
            >
              <ChevronRight className={`size-4 shrink-0 transition-transform ${isOpen ? "rotate-90" : ""}`} />
              <span className="min-w-0 flex-1 truncate">{character}</span>
              {all.some((v) => v.start) && <Default text={t("default.start")} filled />}
              {chosen && !isOpen && <span className="size-1.5 shrink-0 rounded-full bg-primary" />}
              <span className="text-xs font-normal text-muted-foreground tabular-nums">{all.length}</span>
            </button>
            {isOpen &&
              group(all, (v) => v.pose).map(([pose, items]) => (
                <div key={pose} className="mb-1 pl-3">
                  <h3 className="px-2 pt-1 text-xs text-muted-foreground">{pose}</h3>
                  {items.map((item) => (
                    <button
                      key={item.key}
                      type="button"
                      disabled={disabled}
                      aria-current={item.key === current}
                      className="flex w-full items-center gap-2 rounded-md px-2 py-1 text-left text-sm hover:bg-muted aria-current:bg-accent aria-current:font-medium"
                      onClick={() => onPick(item)}
                    >
                      <span className="flex size-10 shrink-0 items-center justify-center overflow-hidden rounded bg-neutral-800">
                        <img
                          src={pictureUrl(`small/${item.key}`, revision)}
                          alt=""
                          loading="lazy"
                          className="max-h-full max-w-full"
                        />
                      </span>
                      <span className="min-w-0 flex-1 truncate">{item.version}</span>
                      {item.start ? (
                        <Default text={t("default.start")} filled />
                      ) : (
                        item.first && all.length > 1 && <Default text={t("default.first", { name: character })} />
                      )}
                    </button>
                  ))}
                </div>
              ))}
          </section>
        );
      })}
    </nav>
  );
}
