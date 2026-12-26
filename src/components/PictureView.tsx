import { useEffect, useImperativeHandle, useRef, type PointerEvent, type Ref } from "react";
import { ERASES, type Brush } from "@/lib/brush";
import { shrunk, startDrawing, useDrawing, useWheel } from "@/lib/canvas";
import type { Item, Point } from "@/lib/backend";
import { drawItems, drawSmoke, type Smoke, tipOf, useSprites } from "@/lib/items";

export interface PictureViewHandle {
  zoom: (factor: number) => void;
  fit: () => void;
  redraw: () => void;
  /** Looks closely at a part of the picture. */
  show: (x: number, y: number, width: number, height: number) => void;
}

/** The picture before it was changed, in the same size. */
export interface Before {
  image: CanvasImageSource;
  /** "beside": both next to each other, moving together. "behind": pale, where something was removed. */
  where: "beside" | "behind";
  /** What is written above them. */
  names: [before: string, now: string];
}

/** One of several pictures next to each other. They have the same size and move together. */
export interface Pane {
  image: CanvasImageSource;
  /** What is written above it. */
  name: string;
  /** Without the overlay and everything else that is drawn on the picture. */
  bare?: boolean;
}

interface PictureViewProps {
  ref?: Ref<PictureViewHandle>;
  image: CanvasImageSource | null;
  width: number;
  height: number;
  /** Empty edge that the image has around the picture. */
  room?: number;
  /** Left, top, right and bottom of what is visible at first, if that is not only the picture. */
  bounds?: [number, number, number, number];
  before?: Before;
  /** Shown instead of the image. */
  panes?: Pane[];
  /** Color behind transparent parts. */
  background: string;
  /** Cross in pixels of the picture. */
  marker?: Point | null;
  /** Drawn over the picture, in its pixels. */
  items?: Item[];
  smoke?: Smoke | null;
  /** Show where the items can be turned. */
  handles?: boolean;
  /** Draws more on top; `place` gives the spot of a point of the picture. */
  overlay?: (context: CanvasRenderingContext2D, place: (point: Point) => Point) => void;
  /** Shows a ring with a plus or a minus instead of the cross pointer. */
  brush?: Brush;
  /** Ctrl and the mouse wheel. */
  onBrushSize?: (larger: boolean) => void;
  /** Called when the picture is shown in another size. */
  onZoom?: (zoom: number) => void;
  onPress?: (point: Point, zoom: number) => void;
  onDrag?: (point: Point) => void;
  onRelease?: () => void;
  /** Where the pointer is while no button is pressed, null if it left. */
  onHover?: (point: Point | null, zoom: number) => void;
}

const MAX_ZOOM = 24;

/**
 * A picture to look at closely. Mouse wheel: zoom to the pointer, right or middle button: move the
 * view. The left button is reported in pixels of the picture.
 */
export function PictureView(props: PictureViewProps) {
  const { image, width, height, room = 0, before, background, marker, items, smoke, handles, overlay, brush } = props;
  const { onPress, onDrag, onRelease } = props;
  const [boundsLeft, boundsTop, boundsRight, boundsBottom] = props.bounds ?? [0, 0, width, height];
  const canvas = useRef<HTMLCanvasElement>(null);
  useSprites();
  // Zoom and the picture position at the canvas corner
  const view = useRef({ k: 1, x: 0, y: 0, fitted: true });
  const pointer = useRef<Point | null>(null);
  const spare = useRef<HTMLCanvasElement[]>([]);
  const told = useRef(0);

  const panes: Partial<Pane>[] =
    props.panes ??
    (before?.where === "beside" ? [{ image: before.image, name: before.names[0], bare: true }, { name: before.names[1] }] : [{}]);
  const sides = panes.length;
  /** Of one side. */
  const wide = (c: HTMLCanvasElement) => c.clientWidth / sides;
  /** Where the side starts that the left button was pressed on; a line may go over the edge. */
  const pressed = useRef<number | null>(null);
  const sideAt = (c: HTMLCanvasElement, x: number) => Math.min(sides - 1, Math.max(0, Math.floor(x / wide(c)))) * wide(c);

  const fitting = (c: HTMLCanvasElement) =>
    Math.min(wide(c) / (boundsRight - boundsLeft), c.clientHeight / (boundsBottom - boundsTop));
  const place = () => {
    const c = canvas.current!;
    const k = fitting(c);
    view.current = {
      k,
      x: (boundsLeft + boundsRight - wide(c) / k) / 2,
      y: (boundsTop + boundsBottom - c.clientHeight / k) / 2,
      fitted: true,
    };
  };

  const redraw = useDrawing(
    canvas,
    () => {
      if (!canvas.current || !canvas.current.clientWidth) return;
      const { context, height: high } = startDrawing(canvas.current);
      if (!image) return;
      const { k, x, y } = view.current;
      if (told.current !== k) props.onZoom?.((told.current = k));
      const side = wide(canvas.current);
      /** Draws into one side only. */
      const on = (index: number, draw: () => void) => {
        context.save();
        context.beginPath();
        context.rect(index * side, 0, side, high);
        context.clip();
        context.translate(index * side, 0);
        draw();
        context.restore();
      };
      const [left, top] = [-x * k, -y * k];
      const whole = [left - room * k, top - room * k, (width + 2 * room) * k, (height + 2 * room) * k] as const;
      const ring = () => {
        if (!brush || !pointer.current) return;
        let [px, py] = pointer.current;
        const color = brush.erase ? ERASES : brush.color;
        const lines = (path: () => void, width: number) => {
          for (const [style, more] of [["black", 2], [color, 0]] as const) {
            context.strokeStyle = style;
            context.lineWidth = width + more;
            context.beginPath();
            path();
            context.stroke();
          }
        };
        const { radius } = brush;
        let reach = radius;
        if (2 * radius < 1.5 * k) {
          // Only whole pixels are painted: this one
          reach = k / 2;
          [px, py] = [(Math.floor(px / k + x) - x + 0.5) * k, (Math.floor(py / k + y) - y + 0.5) * k];
          if (reach > 2) lines(() => context.rect(px - reach, py - reach, k, k), 2);
        } else if (radius > 2) lines(() => context.arc(px, py, radius, 0, 2 * Math.PI), 2);
        if (reach < 5) {
          // Too small to be seen on its own
          lines(() => {
            for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
              context.moveTo(px + dx * (reach + 3), py + dy * (reach + 3));
              context.lineTo(px + dx * (reach + 8), py + dy * (reach + 8));
            }
          }, 1.5);
        }
        // Plus or minus next to it
        const away = Math.max(reach, 9) * Math.SQRT1_2 + 8;
        const [sx, sy] = [px + away, py + away];
        context.beginPath();
        context.arc(sx, sy, 7.5, 0, 2 * Math.PI);
        context.fillStyle = color;
        context.fill();
        context.lineWidth = 1;
        context.strokeStyle = "black";
        context.stroke();
        context.fillStyle = brush.erase ? "white" : "black";
        context.fillRect(sx - 4, sy - 1, 8, 2);
        if (!brush.erase) context.fillRect(sx - 1, sy - 4, 2, 8);
      };
      const name = (text: string) => {
        context.font = "12px system-ui, sans-serif";
        const w = context.measureText(text).width + 16;
        context.fillStyle = "rgb(0 0 0 / 65%)";
        context.fillRect(8, 8, w, 22);
        context.fillStyle = "#fff";
        context.textBaseline = "middle";
        context.textAlign = "left";
        context.fillText(text, 16, 20);
      };
      const paper = () => {
        context.fillStyle = background;
        context.fillRect(...whole);
        context.imageSmoothingEnabled = k < 4;
      };
      panes.forEach((pane, index) => on(index, () => {
        paper();
        const picture = pane.image ?? image;
        if (pane.bare) {
          context.drawImage(shrunk(picture, k, spare.current), ...whole);
          ring();
          if (pane.name) name(pane.name);
          return;
        }
        if (before?.where === "behind") {
          context.globalAlpha = 0.4;
          context.drawImage(before.image, ...whole);
          context.globalAlpha = 1;
        }
        context.drawImage(shrunk(picture, k, spare.current), ...whole);
        if (items?.length || smoke) {
          context.save();
          context.translate(left, top);
          context.scale(k, k);
          drawItems(context, items ?? []);
          if (smoke) drawSmoke(context, smoke);
          context.restore();
        }
        const line = (path: () => void) => {
          for (const [color, w] of [["black", 4], ["#00ff66", 2]] as const) {
            context.strokeStyle = color;
            context.lineWidth = w;
            context.beginPath();
            path();
            context.stroke();
          }
        };
        if (marker) {
          const [mx, my] = [(marker[0] - x) * k, (marker[1] - y) * k];
          line(() => {
            context.arc(mx, my, 11, 0, 2 * Math.PI);
            for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
              context.moveTo(mx + dx * 5, my + dy * 5);
              context.lineTo(mx + dx * 17, my + dy * 17);
            }
          });
        }
        for (const item of handles && items ? items : []) {
          const [tx, ty] = tipOf(item);
          line(() => context.arc((tx - x) * k, (ty - y) * k, 8, 0, 2 * Math.PI));
        }
        overlay?.(context, ([px, py]) => [(px - x) * k, (py - y) * k]);
        ring();
        if (pane.name) name(pane.name);
      }));
      context.fillStyle = "rgb(255 255 255 / 40%)";
      for (let i = 1; i < sides; i++) context.fillRect(i * side - 0.5, 0, 1, high);
    },
    () => {
      if (view.current.fitted && canvas.current?.clientWidth) place();
    },
  );

  // A picture of another size starts completely visible
  useEffect(() => {
    if (canvas.current?.clientWidth) place();
    redraw();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [width, height]);
  const lastSides = useRef(sides);
  useEffect(() => {
    const c = canvas.current;
    const v = view.current;
    if (c?.clientWidth && v.fitted) place();
    // What was in the middle stays there
    else if (c) v.x += (c.clientWidth / lastSides.current - wide(c)) / 2 / v.k;
    lastSides.current = sides;
    redraw();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [boundsLeft, boundsTop, boundsRight, boundsBottom, sides]);

  const zoom = (factor: number, at?: Point) => {
    const c = canvas.current;
    if (!c || !image) return;
    const [px, py] = at ?? [wide(c) / 2, c.clientHeight / 2];
    const v = view.current;
    const smallest = fitting(c);
    const k = Math.min(MAX_ZOOM, v.k * factor);
    if (k <= smallest) place();
    else view.current = { k, x: v.x + px / v.k - px / k, y: v.y + py / v.k - py / k, fitted: false };
    redraw();
  };

  useImperativeHandle(props.ref, () => ({
    zoom,
    redraw,
    fit: () => {
      place();
      redraw();
    },
    show: (x, y, w, h) => {
      const c = canvas.current;
      if (!c?.clientWidth) return;
      const k = Math.min(MAX_ZOOM, wide(c) / w, c.clientHeight / h);
      view.current = {
        k,
        x: x + (w - wide(c) / k) / 2,
        y: y + (h - c.clientHeight / k) / 2,
        fitted: false,
      };
      redraw();
    },
  }));
  useWheel(canvas, (e) => {
    if (e.ctrlKey && brush && props.onBrushSize) {
      if (e.deltaY) props.onBrushSize(e.deltaY < 0);
      return;
    }
    const from = canvas.current ? sideAt(canvas.current, e.offsetX) : 0;
    zoom(Math.exp(-e.deltaY * 0.002), [e.offsetX - from, e.offsetY]);
  });

  const spot = (e: PointerEvent): Point => {
    const { k, x, y } = view.current;
    const from = pressed.current ?? sideAt(canvas.current!, e.nativeEvent.offsetX);
    return [x + (e.nativeEvent.offsetX - from) / k, y + e.nativeEvent.offsetY / k];
  };

  return (
    <canvas
      ref={canvas}
      className={`absolute inset-0 size-full touch-none ${brush ? "cursor-none" : onPress ? "cursor-crosshair" : ""}`}
      onContextMenu={(e) => e.preventDefault()}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        if (e.button === 0) pressed.current = sideAt(e.currentTarget, e.nativeEvent.offsetX);
        if (e.button === 0 && image) onPress?.(spot(e), view.current.k);
      }}
      onPointerMove={(e) => {
        const from = pressed.current ?? sideAt(e.currentTarget, e.nativeEvent.offsetX);
        pointer.current = [e.nativeEvent.offsetX - from, e.nativeEvent.offsetY];
        if (e.buttons & 6) {
          const v = view.current;
          view.current = {
            ...v,
            x: Math.min(width, Math.max(-wide(e.currentTarget) / v.k, v.x - e.movementX / v.k)),
            y: Math.min(height, Math.max(-e.currentTarget.clientHeight / v.k, v.y - e.movementY / v.k)),
            fitted: false,
          };
        } else if (e.buttons & 1) onDrag?.(spot(e));
        else if (image) props.onHover?.(spot(e), view.current.k);
        if (brush || e.buttons) redraw();
      }}
      // Whichever button was let go last: with two of them there is only this one event
      onPointerUp={() => {
        pressed.current = null;
        onRelease?.();
      }}
      onPointerCancel={() => {
        pressed.current = null;
        onRelease?.();
      }}
      onPointerLeave={() => {
        pointer.current = null;
        props.onHover?.(null, view.current.k);
        if (brush) redraw();
      }}
    />
  );
}
