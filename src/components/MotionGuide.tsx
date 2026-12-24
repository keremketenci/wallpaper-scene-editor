import { useEffect, useRef, type ReactNode } from "react";
import { X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { cn } from "cn";

export type GuideMode = "body" | "eyes" | "hair";

/** What has to be placed, in the order of the numbers in the drawings. The names are those of the points. */
const STEPS: Record<GuideMode, string[]> = {
  body: ["neck", "chest", "width", "waist", "feet", "head", "hips", "knees"],
  eyes: ["corner", "lidTop", "lidBottom"],
  hair: ["paint", "hairTop"],
};
const COLORS = { body: "#facc15", eyes: "#4ade80" };

const SKIN = "#a3a3a3";
const DARK = "#525252";

function Figure() {
  return (
    <g>
      {/* Hair behind the head */}
      <path d="M76 46 C74 18 126 18 124 46 C126 58 124 64 120 70 L80 70 C76 64 74 58 76 46Z" fill={DARK} />
      <g fill="none" stroke={SKIN} strokeLinecap="round" strokeLinejoin="round">
        <path d="M71 90 C64 106 62 118 60 134 C58 148 56 158 55 170" strokeWidth="11" />
        <path d="M129 92 C137 108 139 120 141 136 C143 150 145 160 146 172" strokeWidth="11" />
      </g>
      <g fill={SKIN}>
        <path d="M93 58 L107 58 L107 76 C116 80 126 80 133 87 C135 100 128 112 124 124 C121 134 124 144 129 156 C133 172 129 196 125 214 C126 234 121 256 119 278 L108 278 C108 254 105 238 106 216 L101 180 L99 180 L95 216 C96 238 93 254 93 278 L82 278 C80 256 75 234 76 214 C71 196 68 172 72 154 C77 143 80 134 77 123 C73 111 66 98 68 85 C75 79 85 80 93 76Z" />
        <path d="M82 276 L93 276 L93 284 L76 284 C76 280 79 278 82 276Z M108 276 L119 276 C122 278 125 280 125 284 L108 284Z" />
        <ellipse cx="100" cy="45" rx="15.5" ry="19.5" />
      </g>
      <path d="M83 44 C84 24 116 24 117 44 C110 40 106 36 103 31 C99 38 91 42 83 44Z" fill={DARK} />
    </g>
  );
}

/** A little head of its own, large enough for the hair. */
function Head() {
  return (
    <g>
      <path d="M52 84 C46 14 154 14 148 84 C152 116 150 132 142 146 C136 138 134 130 132 122 L68 122 C66 130 64 138 58 146 C50 132 48 116 52 84Z" fill={DARK} />
      <path d="M88 118 L112 118 L112 140 C124 148 146 148 156 164 L44 164 C54 148 76 148 88 140Z" fill={SKIN} />
      <path d="M68 78 C68 52 132 52 132 78 C133 104 118 130 100 132 C82 130 67 104 68 78Z" fill={SKIN} />
      <path d="M62 84 C62 46 138 46 138 84 C126 80 116 70 108 56 C98 72 80 82 62 84Z" fill={DARK} />
      <path d="M78 92 Q86 86 93 92 M107 92 Q114 86 122 92" stroke={DARK} strokeWidth="3" fill="none" strokeLinecap="round" />
      <path d="M94 116 Q100 119 106 116" stroke={DARK} strokeWidth="2" fill="none" strokeLinecap="round" />
    </g>
  );
}

function OpenEye() {
  return (
    <g>
      <path d="M34 62 C58 22 128 16 166 50 C140 84 66 92 34 62Z" fill="#f5f5f5" />
      <clipPath id="guide-eye">
        <path d="M34 62 C58 22 128 16 166 50 C140 84 66 92 34 62Z" />
      </clipPath>
      <g clipPath="url(#guide-eye)">
        <circle cx="102" cy="52" r="25" fill="#60a5fa" />
        <circle cx="102" cy="52" r="11" fill="#171717" />
        <circle cx="111" cy="43" r="5" fill="#fff" />
      </g>
      <path d="M30 64 C54 14 130 6 172 48 C130 26 66 32 30 64Z" fill="#171717" stroke="#171717" strokeWidth="2" strokeLinejoin="round" />
      <path d="M52 73 C78 86 128 84 156 60" stroke={DARK} strokeWidth="2" fill="none" />
    </g>
  );
}

type Spot = [number, number];

/** Numbered like the steps below it. */
function Drawing({ mode, color, current }: { mode: GuideMode; color: string; current: number }) {
  const dot = (n: number, [x, y]: Spot, key = String(n)) => (
    <g key={key}>
      {n === current && <circle cx={x} cy={y} r="13" fill={color} opacity="0.35" />}
      <circle cx={x} cy={y} r="8" fill={color} stroke="#000" strokeWidth="1.5" />
      <text x={x} y={y + 0.5} textAnchor="middle" dominantBaseline="central" fontSize="10.5" fontWeight="700" fill="#000">
        {n + 1}
      </text>
    </g>
  );
  const lines = (d: string, dashed = false) => (
    <g fill="none" strokeLinejoin="round">
      <path d={d} stroke="rgb(0 0 0 / 60%)" strokeWidth="4" />
      <path d={d} stroke={color} strokeWidth="1.8" strokeDasharray={dashed ? "4 3" : undefined} />
    </g>
  );
  const drawings: Record<GuideMode, { box: string; content: ReactNode }> = {
    body: {
      box: "20 14 160 278",
      content: (
        <>
          <Figure />
          {lines("M100 280 L100 136 L100 104 L100 71 L100 50 M72 99 L128 109")}
          {[[100, 71], [100, 104], [128, 109], [100, 136], [100, 280], [100, 50], [100, 164], [100, 222]].map((at, i) => dot(i, at as Spot))}
        </>
      ),
    },
    eyes: {
      box: "14 0 172 100",
      content: (
        <>
          <OpenEye />
          {lines("M33 62 L104 17 L167 50 L104 81Z", true)}
          {dot(0, [33, 62], "left")}
          {dot(0, [167, 50], "right")}
          {dot(1, [104, 17])}
          {dot(2, [104, 81])}
        </>
      ),
    },
    hair: {
      box: "30 14 140 150",
      content: (
        <>
          <Head />
          <g fill={color} opacity="0.6">
            <path d="M53 78 L66 82 C66 100 68 112 68 122 C66 130 64 138 58 146 C50 132 48 104 53 78Z" />
            <path d="M147 78 L134 82 C134 100 132 112 132 122 C134 130 136 138 142 146 C150 132 152 104 147 78Z" />
          </g>
          {dot(0, [58, 112], "left")}
          {dot(0, [142, 112], "right")}
          {dot(1, [100, 32])}
        </>
      ),
    },
  };
  const { box, content } = drawings[mode];
  return (
    <svg viewBox={box} className={cn("mx-auto w-full", mode === "body" ? "max-h-60" : "max-h-44")} aria-hidden>
      {content}
    </svg>
  );
}

interface MotionGuideProps {
  mode: GuideMode;
  /** Color of the painted hair. */
  paint: string;
  /** The name of the point that is dragged now. */
  current: string | null;
  /** The program can look for the points itself. */
  canFind: boolean;
  onClose: () => void;
}

/** Shows where the points belong, next to the picture so that both can be seen. */
export function MotionGuide({ mode, paint, current, canFind, onClose }: MotionGuideProps) {
  const { t } = useTranslation();
  const name = (step: string) => t(step === "paint" ? "motion.guide.paintName" : `motion.${step}`);
  const steps = STEPS[mode];
  const color = mode === "hair" ? paint : COLORS[mode];
  const marked = useRef<HTMLLIElement>(null);
  useEffect(() => {
    if (current) marked.current?.scrollIntoView({ block: "nearest" });
  }, [current]);
  return (
    <div className="flex w-60 shrink-0 flex-col border-r" role="complementary" aria-label={t("motion.guide.title")}>
      <div className="flex items-center justify-between gap-2 py-1.5 pr-1.5 pl-3 text-sm font-medium">
        {t("motion.guide.title")}
        <Button variant="ghost" size="icon-sm" title={t("motion.guide.close")} onClick={onClose}>
          <X />
        </Button>
      </div>
      <div className="min-h-0 flex-1 space-y-3 overflow-y-auto px-3 pb-3 text-xs leading-relaxed">
        <div className="rounded-lg bg-neutral-800 p-2">
          <Drawing mode={mode} color={color} current={steps.findIndex((s) => name(s) === current)} />
        </div>
        <ol className="space-y-1">
          {steps.map((step, i) => (
            <li
              key={step}
              ref={name(step) === current ? marked : undefined}
              className={cn("flex gap-2 rounded-md p-1.5", name(step) === current && "bg-muted")}
            >
              <span
                className="flex size-4.5 shrink-0 items-center justify-center rounded-full text-[0.65rem] font-bold text-black"
                style={{ background: color }}
              >
                {i + 1}
              </span>
              <span>
                <span className="block font-medium">{name(step)}</span>
                <span className="text-muted-foreground">{t(`motion.guide.${step}`)}</span>
              </span>
            </li>
          ))}
        </ol>
        <p className="px-1.5 text-muted-foreground">{t(canFind ? "motion.guide.find" : "motion.guide.try")}</p>
      </div>
    </div>
  );
}
