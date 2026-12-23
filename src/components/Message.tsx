import { CircleAlert, CircleCheck, Info, Loader2 } from "lucide-react";

export interface MessageContent {
  kind: "info" | "busy" | "done" | "problem";
  text: string;
}

const LOOKS = {
  info: { Icon: Info, className: "bg-muted text-foreground" },
  busy: { Icon: Loader2, className: "bg-muted text-foreground" },
  done: { Icon: CircleCheck, className: "bg-emerald-500/10 text-emerald-700 dark:text-emerald-400" },
  problem: { Icon: CircleAlert, className: "bg-destructive/10 text-destructive" },
};

export function Message({ message }: { message: MessageContent | null }) {
  if (!message) return null;
  const { Icon, className } = LOOKS[message.kind];
  return (
    <div role="status" className={`flex gap-2 rounded-lg px-3 py-2 text-sm ${className}`}>
      <Icon className={`mt-0.5 size-4 shrink-0 ${message.kind === "busy" ? "animate-spin" : ""}`} />
      <p className="min-w-0 break-words whitespace-pre-line select-text">{message.text}</p>
    </div>
  );
}
