import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ColorField } from "@/components/ColorField";
import { DisplayPreview, type Shown } from "@/components/DisplayPreview";
import { GridSettings } from "@/components/PlaceButtons";
import { Info } from "@/components/Info";
import { Message, type MessageContent } from "@/components/Message";
import { UndoButton } from "@/components/UndoButton";
import { VersionList } from "@/components/VersionList";
import {
  backend, loadImage, nextRevision, pictureUrl, problemText,
  type Color, type DisplayPlaces, type DisplaySetting, type DisplayValue, type Movable, type Point, type Version,
} from "@/lib/backend";
import { cssColor } from "@/lib/color";
import { applies, arrangementOf, isMovable, PARTS, SIZES, type Part, type Song, type Values } from "@/lib/display";
import { useHistory, useUndoKey } from "@/lib/history";
import { useBusy, useProject } from "@/project/ProjectContext";
import { Button } from "@/shadcn/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/shadcn/ui/select";
import { Slider } from "@/shadcn/ui/slider";
import { Switch } from "@/shadcn/ui/switch";

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** The names of settings that several parts have, and of those that only one has. */
function labelOf(name: string): string {
  const shared = ["opacity", "color", "size", "layer", "style", "strength", "speed"].find((end) => name.endsWith(end));
  return shared ?? (name.startsWith("lock") ? "lock" : name);
}

/** Steps like 0.05 without errors like 0.15000000000000002. */
function fitting(value: number, { min, max, step }: DisplaySetting): number {
  const by = step ?? 0.05;
  const n = Math.round(value / by) * by;
  return Number(Math.min(max ?? n, Math.max(min ?? n, n)).toFixed(3));
}

/**
 * The clock, the media display, the heart and everything else around the character. What is set here
 * are the normal values of the wallpaper. `saves` counts up when a picture was changed.
 */
export function Display({ saves, active }: { saves: number; active: boolean }) {
  const { t } = useTranslation();
  const { overview, revision, reload, guard } = useProject();
  const [character, setCharacter] = useState<(Shown & { key: string }) | null>(null);
  const [part, setPart] = useState<Part>("clock");
  /** Only what was touched since the last save. */
  const [values, setValues] = useState<Values>({});
  const [places, setPlaces] = useState<DisplayPlaces>({});
  const [busy, setBusy] = useBusy("display");
  const [message, setMessage] = useState<MessageContent | null>(null);
  const page = useRef<HTMLDivElement>(null);
  const history = useHistory({ values, places }, (old) => {
    setValues(old.values);
    setPlaces(old.places);
  });
  const undo = () => {
    if (busy) return;
    setMessage(null);
    history.undo();
  };
  useUndoKey(page, undo);

  const versions = overview?.versions ?? [];
  const settings = overview?.display.settings ?? {};
  const saved = arrangementOf(overview?.display ?? { settings: {}, places: {} });
  const shown = { values: { ...saved.values, ...values }, places: { ...saved.places, ...places } };
  const newValues = Object.fromEntries(Object.entries(values).filter(([name, v]) => !same(v, saved.values[name])));
  const newPlaces: DisplayPlaces = Object.fromEntries(
    Object.entries(places).filter(([name, at]) => !same(at, saved.places[name as Movable])),
  );
  const changed = Object.keys(newValues).length > 0 || Object.keys(newPlaces).length > 0;
  guard.current.arranging = changed;

  const parts = (Object.keys(PARTS) as Part[]).filter((p) => settings[PARTS[p][0]]);
  const open = parts.includes(part) ? part : (parts[0] ?? "background");
  const song: Song = [t("display.songTitle"), t("display.songArtist")];

  const fail = useCallback((e: unknown) => setMessage({ kind: "problem", text: problemText(e, t) }), [t]);

  const wanted = useRef("");
  const show = async (item: Version) => {
    wanted.current = item.key;
    try {
      const [{ place, items }, image] = await Promise.all([
        backend.versionDetails(item.key),
        loadImage(pictureUrl(`worn/${item.key}`, nextRevision())),
      ]);
      if (wanted.current === item.key) setCharacter({ key: item.key, image, place, items });
    } catch (e) {
      if (wanted.current === item.key) fail(e);
    }
  };
  // The pictures and places may have changed on the other pages
  const seen = useRef(-1);
  useEffect(() => {
    if (!active || seen.current === revision) return;
    seen.current = revision;
    const item = versions.find((v) => v.key === wanted.current) ?? versions[0];
    if (item) void show(item);
    else setCharacter(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [revision, active]);

  const change = (name: string, value: DisplayValue) => {
    const setting = settings[name];
    if (!setting) return;
    setMessage(null);
    setValues((old) => ({ ...old, [name]: typeof value === "number" ? fitting(value, setting) : value }));
  };

  const movePart = (name: Movable, at: Point) => {
    setMessage(null);
    setPlaces((old) => ({ ...old, [name]: at }));
  };

  const save = async () => {
    setBusy(true);
    setMessage({ kind: "busy", text: t("characters.saving") });
    try {
      await backend.saveDisplay({ settings: newValues, places: newPlaces });
      await reload();
      history.opened(false);
      setValues({});
      setPlaces({});
      setMessage({ kind: "done", text: t("display.saved") });
    } catch (e) {
      fail(e);
    }
    setBusy(false);
  };

  const row = (name: string) => {
    const setting = settings[name];
    if (!setting) return null;
    const value = shown.values[name];
    const label = t(`display.settings.${labelOf(name)}`);
    if (setting.type === "bool") {
      return (
        <label key={name} className="flex items-center justify-between gap-2 text-sm">
          {label}
          <Switch checked={value === true} disabled={busy} onCheckedChange={(on) => change(name, on)} />
        </label>
      );
    }
    if (setting.type === "color") {
      return (
        <div key={name} className="space-y-2 text-sm">
          <span>{label}</span>
          <ColorField color={value as Color} disabled={busy} onColor={(color) => change(name, color)} />
        </div>
      );
    }
    if (setting.type === "combo") {
      const kind = labelOf(name) === "layer" ? "layer" : name;
      const text = (option: string) => t(`display.options.${kind}.${option}`, option);
      return (
        <div key={name} className="space-y-2 text-sm">
          <span>{label}</span>
          <Select value={String(value)} disabled={busy} onValueChange={(v) => v !== null && change(name, v)}>
            <SelectTrigger className="w-full" aria-label={label}>
              <SelectValue>{(v: string) => text(v)}</SelectValue>
            </SelectTrigger>
            <SelectContent>
              {setting.options.map((option) => (
                <SelectItem key={option} value={option}>
                  {text(option)}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      );
    }
    const n = Number(value);
    const written =
      name === "audiobarcount" ? String(n) : name === "mousetraillength" ? t("display.seconds", { n }) : `${Math.round(n * 100)}%`;
    return (
      <div key={name} className="space-y-2 text-sm">
        <div className="flex justify-between">
          {label}
          <span className="text-muted-foreground tabular-nums">{written}</span>
        </div>
        <Slider
          aria-label={label}
          min={setting.min ?? 0}
          max={setting.max ?? 1}
          step={setting.step ?? 0.05}
          value={[n]}
          disabled={busy}
          onValueChange={(v) => change(name, typeof v === "number" ? v : v[0])}
        />
      </div>
    );
  };

  /** "Position X" and "Position Y" as in Wallpaper Engine. */
  const placeRows = (name: Movable) => {
    const at = shown.places[name];
    if (!at) return <p className="text-xs text-muted-foreground">{t("display.fixed")}</p>;
    return (["x", "y"] as const).map((axis, i) => (
      <div key={axis} className="space-y-2 text-sm">
        <div className="flex justify-between">
          {t(`display.position.${axis}`)}
          <span className="text-muted-foreground tabular-nums">{at[i]}</span>
        </div>
        <Slider
          aria-label={t(`display.position.${axis}`)}
          min={0}
          max={100}
          step={0.05}
          value={[at[i]]}
          disabled={busy}
          onValueChange={(v) => {
            const n = Number((typeof v === "number" ? v : v[0]).toFixed(2));
            movePart(name, axis === "x" ? [n, at[1]] : [at[0], n]);
          }}
        />
      </div>
    ));
  };

  return (
    <div ref={page} className="flex h-full">
      <VersionList
        label={t("tabs.display")}
        versions={versions}
        current={character?.key}
        disabled={busy}
        revision={saves}
        onPick={(item) => void show(item)}
      />
      <section className="relative min-w-0 flex-1 bg-neutral-800">
        <DisplayPreview
          character={character}
          shown={shown}
          selected={open}
          background={cssColor((shown.values.backgroundcolor as Color | undefined) ?? overview?.background ?? [21, 33, 31])}
          song={song}
          disabled={busy}
          onSelect={setPart}
          onPlace={movePart}
          onSize={(name, size) => change(SIZES[name], size)}
        />
      </section>
      <aside className="flex w-80 shrink-0 flex-col border-l">
        <div className="min-h-0 flex-1 space-y-5 overflow-y-auto p-4">
          <h2 className="mb-2 flex items-center gap-1 text-sm font-medium">
            {t("tabs.display")}
            <Info text={t("display.hint")} />
          </h2>
          <nav className="grid grid-cols-2 gap-1.5" aria-label={t("tabs.display")}>
            {parts.map((p) => (
              <Button
                key={p}
                variant={p === open ? "default" : "outline"}
                size="sm"
                aria-pressed={p === open}
                className={p !== "background" && shown.values[PARTS[p][0]] !== true ? "opacity-60" : undefined}
                onClick={() => setPart(p)}
              >
                {t(`display.${p}`)}
              </Button>
            ))}
          </nav>
          <section className="space-y-4">
            <h2 className="flex items-center gap-1 text-sm font-medium">
              {t(`display.${open}`)}
              {open === "reaction" && <Info text={t("display.reactionHint")} />}
            </h2>
            {open !== "background" && row(PARTS[open][0])}
            {(open === "background" || shown.values[PARTS[open][0]] === true) &&
              PARTS[open].slice(open === "background" ? 0 : 1).filter((name) => applies(name, shown.values)).map(row)}
            {isMovable(open) && shown.values[PARTS[open][0]] === true && placeRows(open)}
          </section>
          <section className="space-y-2">
            <GridSettings />
          </section>
        </div>
        <div className="grid shrink-0 grid-cols-2 gap-2 border-t p-4">
          <Button size="lg" className="col-span-2" disabled={busy || !changed} onClick={() => void save()}>
            {t("characters.save")}
          </Button>
          <UndoButton size="lg" disabled={busy || !history.canUndo} onUndo={undo} />
          <Button
            size="lg"
            variant="outline"
            disabled={busy || !changed}
            onClick={() => {
              setValues({});
              setPlaces({});
              setMessage(null);
            }}
          >
            {t("place.reset")}
          </Button>
          <div className="col-span-2 empty:hidden">
            <Message message={message} />
          </div>
        </div>
      </aside>
    </div>
  );
}
