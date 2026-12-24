import { useEffect, useImperativeHandle, useRef, type PointerEvent, type Ref } from "react";
import { startDrawing, useDrawing, useWheel } from "@/lib/canvas";
import type { Item, Point } from "@/lib/backend";
import { drawItems, tipOf, useSprites } from "@/lib/items";

export interface PictureViewHandle {
  zoom: (factor: number) => void;
  fit: () => void;
  redraw: () => void;
  /** Looks closely at a part of the picture. */
  show: (x: number, y: number, width: number, height: number) => void;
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
  /** Color behind transparent parts. */
  background: string;
  /** Cross in pixels of the picture. */
  marker?: Point | null;
  /** Drawn over the picture, in its pixels. */
  items?: Item[];
  /** Show where the items can be turned. */
  handles?: boolean;
  /** Draws more on top; `place` gives the spot of a point of the picture. */
  overlay?: (context: CanvasRenderingContext2D, place: (point: Point) => Point) => void;
  /** Radius of the brush on the screen; shows a ring instead of the cross pointer. */
  brush?: number;
  onPress?: (point: Point, zoom: number) => void;
  onDrag?: (point: Point) => void;
  onRelease?: () => void;
}

const MAX_ZOOM = 24;

/**
 * A picture to look at closely. Mouse wheel: zoom to the pointer, right or middle button: move the
 * view. The left button is reported in pixels of the picture.
 */
export function PictureView(props: PictureViewProps) {
  const { image, width, height, room = 0, background, marker, items, handles, overlay, brush } = props;
  const { onPress, onDrag, onRelease } = props;
  const [boundsLeft, boundsTop, boundsRight, boundsBottom] = props.bounds ?? [0, 0, width, height];
  const canvas = useRef<HTMLCanvasElement>(null);
  useSprites();
  // Zoom and the picture position at the canvas corner
  const view = useRef({ k: 1, x: 0, y: 0, fitted: true });
  const pointer = useRef<Point | null>(null);

  const fitting = (c: HTMLCanvasElement) =>
    Math.min(c.clientWidth / (boundsRight - boundsLeft), c.clientHeight / (boundsBottom - boundsTop));
  const place = () => {
    const c = canvas.current!;
    const k = fitting(c);
    view.current = {
      k,
      x: (boundsLeft + boundsRight - c.clientWidth / k) / 2,
      y: (boundsTop + boundsBottom - c.clientHeight / k) / 2,
      fitted: true,
    };
  };

  const redraw = useDrawing(
    canvas,
    () => {
      if (!canvas.current || !canvas.current.clientWidth) return;
      const { context } = startDrawing(canvas.current);
      if (!image) return;
      const { k, x, y } = view.current;
      const [left, top] = [-x * k, -y * k];
      const whole = [left - room * k, top - room * k, (width + 2 * room) * k, (height + 2 * room) * k] as const;
      context.fillStyle = background;
      context.fillRect(...whole);
      context.imageSmoothingEnabled = k < 4;
      context.drawImage(image, ...whole);
      if (items?.length) {
        context.save();
        context.translate(left, top);
        context.scale(k, k);
        drawItems(context, items);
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
      if (brush && pointer.current) {
        const [px, py] = pointer.current;
        context.lineWidth = 1;
        for (const [color, r] of [["black", brush], ["white", Math.max(1, brush - 1)]] as const) {
          context.strokeStyle = color;
          context.beginPath();
          context.arc(px, py, r, 0, 2 * Math.PI);
          context.stroke();
        }
      }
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
  useEffect(() => {
    if (canvas.current?.clientWidth && view.current.fitted) place();
    redraw();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [boundsLeft, boundsTop, boundsRight, boundsBottom]);

  const zoom = (factor: number, at?: Point) => {
    const c = canvas.current;
    if (!c || !image) return;
    const [px, py] = at ?? [c.clientWidth / 2, c.clientHeight / 2];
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
      const k = Math.min(MAX_ZOOM, c.clientWidth / w, c.clientHeight / h);
      view.current = {
        k,
        x: x + (w - c.clientWidth / k) / 2,
        y: y + (h - c.clientHeight / k) / 2,
        fitted: false,
      };
      redraw();
    },
  }));
  useWheel(canvas, (e) => zoom(Math.exp(-e.deltaY * 0.002), [e.offsetX, e.offsetY]));

  const spot = (e: PointerEvent): Point => {
    const { k, x, y } = view.current;
    return [x + e.nativeEvent.offsetX / k, y + e.nativeEvent.offsetY / k];
  };

  return (
    <canvas
      ref={canvas}
      className={`absolute inset-0 size-full touch-none ${brush ? "cursor-none" : onPress ? "cursor-crosshair" : ""}`}
      onContextMenu={(e) => e.preventDefault()}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        if (e.button === 0 && image) onPress?.(spot(e), view.current.k);
      }}
      onPointerMove={(e) => {
        pointer.current = [e.nativeEvent.offsetX, e.nativeEvent.offsetY];
        if (e.buttons & 6) {
          const v = view.current;
          view.current = {
            ...v,
            x: Math.min(width, Math.max(-e.currentTarget.clientWidth / v.k, v.x - e.movementX / v.k)),
            y: Math.min(height, Math.max(-e.currentTarget.clientHeight / v.k, v.y - e.movementY / v.k)),
            fitted: false,
          };
        } else if (e.buttons & 1) onDrag?.(spot(e));
        if (brush || e.buttons) redraw();
      }}
      // Whichever button was let go last: with two of them there is only this one event
      onPointerUp={() => onRelease?.()}
      onPointerCancel={() => onRelease?.()}
      onPointerLeave={() => {
        pointer.current = null;
        if (brush) redraw();
      }}
    />
  );
}
