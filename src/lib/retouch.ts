import type { Cut, Point, Stroke } from "@/lib/backend";
import { drawLine } from "@/lib/brush";

/**
 * The cutout with the brush lines drawn by hand, for the preview. The backend draws the same lines
 * into the real picture when it is added (`retouch` in cutout.rs).
 */
export class Retouched {
  readonly canvas = document.createElement("canvas");
  private readonly context = this.canvas.getContext("2d")!;
  private readonly restore: CanvasPattern;

  constructor(
    private readonly cut: Cut,
    private readonly cutout: HTMLImageElement,
    /** What "bring back" shows: the picture before the background was removed. */
    readonly original: HTMLImageElement,
  ) {
    this.canvas.width = cut.width;
    this.canvas.height = cut.height;
    this.restore = this.context.createPattern(original, "no-repeat")!;
  }

  redraw(strokes: Stroke[]) {
    this.context.globalCompositeOperation = "source-over";
    this.context.clearRect(0, 0, this.canvas.width, this.canvas.height);
    this.context.drawImage(this.cutout, 0, 0);
    for (const s of strokes) this.draw(s, s.points);
  }

  /** Draws a part of a line; one point makes a dot. */
  draw(stroke: Stroke, points: Point[]) {
    const { context, cut } = this;
    context.globalCompositeOperation = stroke.erase ? "destination-out" : "source-over";
    const at = ([x, y]: Point): Point => [(x - cut.crop[0]) * cut.factor, (y - cut.crop[1]) * cut.factor];
    drawLine(context, points.map(at), 2 * stroke.radius * cut.factor, stroke.erase ? "#000" : this.restore);
  }
}
