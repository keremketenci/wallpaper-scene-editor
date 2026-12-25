import { Undo2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";

interface UndoButtonProps {
  size?: "sm" | "lg";
  disabled: boolean;
  onUndo: () => void;
}

/** The same everywhere. Goes with `useUndoKey`. */
export function UndoButton({ size = "sm", disabled, onUndo }: UndoButtonProps) {
  const { t } = useTranslation();
  return (
    <Button variant="outline" size={size} title="Ctrl+Z" disabled={disabled} onClick={onUndo}>
      <Undo2 /> {t("tools.undo")}
    </Button>
  );
}
