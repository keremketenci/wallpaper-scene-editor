import { useState } from "react";
import { useTranslation } from "react-i18next";
import { pictureUrl, type Version } from "@/lib/backend";
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/shadcn/ui/alert-dialog";
import { Button } from "@/shadcn/ui/button";
import { Checkbox } from "@/shadcn/ui/checkbox";

const part = (v: Version, n: number) => v.key.split("/")[n];

/** The versions something can be copied to: only the same pose has everything on about the same spot. Its own character first. */
export function copyTargets(from: Version, versions: Version[]): Version[] {
  const same = versions.filter((v) => v.id !== from.id && part(v, 1) === part(from, 1));
  const own = (v: Version) => part(v, 0) === part(from, 0);
  return [...same.filter(own), ...same.filter((v) => !own(v))];
}

interface CopyDialogProps {
  title: string;
  text: string;
  /** Name of the character it comes from. */
  character: string;
  targets: Version[];
  /** There are changes, they are saved first. */
  unsaved: boolean;
  revision: number;
  onCancel: () => void;
  onCopy: (keys: string[]) => void;
}

/** Asks to which versions something is copied. Only there while it is open, so it starts empty every time. */
export function CopyDialog({ title, text, character: own, targets, unsaved, revision, onCancel, onCopy }: CopyDialogProps) {
  const { t } = useTranslation();
  const [chosen, setChosen] = useState<string[]>([]);
  const characters = [...new Set(targets.map((v) => v.character))];
  const set = (keys: string[], on: boolean) =>
    setChosen((old) => [...old.filter((k) => !keys.includes(k)), ...(on ? keys : [])]);
  return (
    <AlertDialog open onOpenChange={(open) => !open && onCancel()}>
      <AlertDialogContent className="sm:max-w-md!">
        <AlertDialogHeader>
          <AlertDialogTitle>{title}</AlertDialogTitle>
          <AlertDialogDescription>{text}</AlertDialogDescription>
        </AlertDialogHeader>
        <div className="-mx-2 max-h-[55vh] space-y-3 overflow-y-auto px-2 text-sm">
          {characters.map((character, i) => {
            const keys = targets.filter((v) => v.character === character).map((v) => v.key);
            const count = keys.filter((k) => chosen.includes(k)).length;
            return (
              <section key={character}>
                {character !== own && (i === 0 || characters[i - 1] === own) && (
                  <h3 className="mb-2 border-t px-2 pt-3 text-xs text-muted-foreground">{t("copy.others")}</h3>
                )}
                {keys.length > 1 ? (
                  <label className="flex items-center gap-2 rounded-md px-2 py-1 font-medium hover:bg-muted">
                    <Checkbox
                      checked={count === keys.length}
                      indeterminate={count > 0 && count < keys.length}
                      onCheckedChange={(on) => set(keys, on)}
                    />
                    <span className="min-w-0 flex-1 truncate">{character}</span>
                  </label>
                ) : (
                  <p className="truncate px-2 py-1 font-medium">{character}</p>
                )}
                {targets
                  .filter((v) => v.character === character)
                  .map((v) => (
                    <label key={v.key} className="ml-6 flex items-center gap-2 rounded-md px-2 py-1 hover:bg-muted">
                      <Checkbox checked={chosen.includes(v.key)} onCheckedChange={(on) => set([v.key], on)} />
                      <span className="flex size-10 shrink-0 items-center justify-center overflow-hidden rounded bg-neutral-800">
                        <img src={pictureUrl(`small/${v.key}`, revision)} alt="" className="max-h-full max-w-full" />
                      </span>
                      <span className="min-w-0 flex-1 truncate">{v.version}</span>
                    </label>
                  ))}
              </section>
            );
          })}
        </div>
        <AlertDialogFooter>
          <AlertDialogCancel>{t("confirm.cancel")}</AlertDialogCancel>
          <Button
            disabled={!chosen.length}
            onClick={() => onCopy(targets.map((v) => v.key).filter((k) => chosen.includes(k)))}
          >
            {chosen.length ? t(unsaved ? "copy.saveAndCopy" : "copy.action", { count: chosen.length }) : t("copy.none")}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
