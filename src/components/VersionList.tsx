import { pictureUrl, type Item } from "@/lib/backend";

/** Groups in the order of the list, which the backend already sorted. */
function group<T>(list: T[], key: (item: T) => string): [string, T[]][] {
  const groups = new Map<string, T[]>();
  for (const item of list) groups.set(key(item), [...(groups.get(key(item)) ?? []), item]);
  return [...groups];
}

interface VersionListProps {
  label: string;
  versions: Item[];
  /** Key of the version that is shown. */
  current?: string;
  disabled?: boolean;
  /** Counts up when a picture was changed, so the small ones are loaded again. */
  revision: number;
  onPick: (item: Item) => void;
}

/** The characters of the wallpaper with their poses and versions. */
export function VersionList({ label, versions, current, disabled, revision, onPick }: VersionListProps) {
  return (
    <nav className="w-72 shrink-0 overflow-y-auto border-r p-3" aria-label={label}>
      {group(versions, (v) => v.character).map(([character, poses]) => (
        <section key={character} className="mb-4">
          <h2 className="px-2 pb-1 text-sm font-semibold">{character}</h2>
          {group(poses, (v) => v.pose).map(([pose, items]) => (
            <div key={pose} className="mb-1">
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
                  {item.version}
                </button>
              ))}
            </div>
          ))}
        </section>
      ))}
    </nav>
  );
}
