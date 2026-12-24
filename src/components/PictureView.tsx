import { useEffect, useImperativeHandle, useRef, type PointerEvent, type Ref } from "react";
import { startDrawing, useDrawing, useWheel } from "@/lib/canvas";
import type { Item, Point } from "@/lib/backend";
import { drawItems, tipOf, useSprites } from "@/lib/items";

export interface PictureViewHandle {
  zoom: (factor: number) => void;
  fit: () => void;
  redraw: () => void;
}

interface PictureViewProps {
  ref?: Ref<PictureViewHandle>;
  image: CanvasImageSource | null;
  width: number;
  height: number;
  /** Color behind transparent parts. */
  background: string;
  /** Cross in pixels of the picture. */
  marker?: Point | null;
  /** Drawn over the picture, in its pixels. */
  items?: Item[];
  /** Show where the items can be turned. */
  handles?: boolean;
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
  const { image, width, height, background, marker, items, handles, brush, onPress, onDrag, onRelease } = props;
  const canvas = useRef<HTMLCanvasElement>(null);
  useSprites();
  // Zoom and the picture position at the canvas corner
  const view = useRef({ k: 1, x: 0, y: 0, fitted: true });
  const pointer = useRef<Point | null>(null);

  const place = () => {
    const c = canvas.current!;
    const k = Math.min(c.clientWidth / width, c.clientHeight / height);
    view.current = {
      k,
      x: (width - c.clientWidth / k) / 2,
      y: (height - c.clientHeight / k) / 2,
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
      context.fillStyle = background;
      context.fillRect(left, top, width * k, height * k);
      context.imageSmoothingEnabled = k < 4;
      context.drawImage(image, left, top, width * k, height * k);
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

  const zoom = (factor: number, at?: Point) => {
    const c = canvas.current;
    if (!c || !image) return;
    const [px, py] = at ?? [c.clientWidth / 2, c.clientHeight / 2];
    const v = view.current;
    const smallest = Math.min(c.clientWidth / width, c.clientHeight / height);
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
      onPointerUp={(e) => {
        if (e.button === 0) onRelease?.();
      }}
      onPointerLeave={() => {
        pointer.current = null;
        if (brush) redraw();
      }}
    />
  );
}
