import { useTranslation } from "react-i18next";
import { pictureUrl, type SavedPhoto } from "@/lib/backend";

interface SavedPhotosProps {
  photos: SavedPhoto[];
  /** Name of the photo that is being changed. */
  current?: string;
  disabled?: boolean;
  onOpen: (photo: SavedPhoto) => void;
}

/** The photos in the folder of the wallpaper, the newest first. A click opens one for changes. */
export function SavedPhotos({ photos, current, disabled, onOpen }: SavedPhotosProps) {
  const { t } = useTranslation();
  if (photos.length === 0) return null;
  return (
    <section className="shrink-0 border-t bg-background p-3" aria-label={t("photo.list")}>
      <h2 className="mb-2 text-sm font-medium">{t("photo.list")}</h2>
      <div className="flex gap-2 overflow-x-auto p-1">
        {photos.map((photo) => (
          <button
            key={photo.name}
            type="button"
            disabled={disabled || !photo.key}
            aria-current={photo.name === current}
            title={photo.key ? photo.name : `${photo.name}\n${t("photo.locked")}`}
            className="aspect-video h-20 shrink-0 overflow-hidden rounded-md ring-1 ring-border hover:ring-2 hover:ring-ring disabled:ring-1 disabled:ring-border aria-current:ring-2 aria-current:ring-primary"
            onClick={() => onOpen(photo)}
          >
            <img
              src={pictureUrl(`photo/${encodeURIComponent(photo.name)}`, photo.modified)}
              alt={photo.name}
              loading="lazy"
              className={`size-full object-contain ${photo.key ? "" : "opacity-40"}`}
            />
          </button>
        ))}
      </div>
    </section>
  );
}
