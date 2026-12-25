import { useEffect, useRef, type RefObject } from "react";

/** Prepares a canvas for sharp drawing in CSS pixels and clears it. */
export function startDrawing(canvas: HTMLCanvasElement) {
  const { clientWidth: width, clientHeight: height } = canvas;
  const ratio = window.devicePixelRatio;
  const [w, h] = [Math.round(width * ratio), Math.round(height * ratio)];
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
  }
  const context = canvas.getContext("2d")!;
  context.setTransform(ratio, 0, 0, ratio, 0, 0);
  context.clearRect(0, 0, width, height);
  context.imageSmoothingQuality = "high";
  return { context, width, height };
}

/**
 * Makes a canvas smaller in halves until it is about as large as it is shown. Drawn in one step it gets
 * jagged edges, other than an image. "spare" is kept for the next time.
 */
export function shrunk(image: CanvasImageSource, scale: number, spare: HTMLCanvasElement[]): CanvasImageSource {
  if (!(image instanceof HTMLCanvasElement)) return image;
  let from = image;
  let left = scale * window.devicePixelRatio;
  for (let i = 0; left < 0.5 && i < 6; i++, left *= 2) {
    const to = (spare[i] ??= document.createElement("canvas"));
    const [w, h] = [Math.max(1, Math.round(from.width / 2)), Math.max(1, Math.round(from.height / 2))];
    if (to.width !== w || to.height !== h) [to.width, to.height] = [w, h];
    const context = to.getContext("2d")!;
    context.clearRect(0, 0, w, h);
    context.drawImage(from, 0, 0, w, h);
    from = to;
  }
  return from;
}

/**
 * Redraws at most once per frame: after every render and whenever the returned function is called.
 * `resized` runs before drawing when the canvas has a new size.
 */
export function useDrawing(
  canvas: RefObject<HTMLCanvasElement | null>,
  draw: () => void,
  resized?: () => void,
) {
  const latest = useRef({ draw, resized });
  latest.current = { draw, resized };
  const frame = useRef(0);
  const redraw = useRef(() => {
    cancelAnimationFrame(frame.current);
    frame.current = requestAnimationFrame(() => latest.current.draw());
  }).current;

  useEffect(redraw);
  useEffect(() => {
    if (!canvas.current) return;
    const observer = new ResizeObserver(() => {
      latest.current.resized?.();
      redraw();
    });
    observer.observe(canvas.current);
    return () => {
      observer.disconnect();
      cancelAnimationFrame(frame.current);
    };
  }, [canvas, redraw]);
  return redraw;
}

/**
 * React cannot stop the page from scrolling on wheel events, a direct listener can. It scrolls if
 * `onWheel` returns false.
 */
export function useWheel(canvas: RefObject<HTMLElement | SVGSVGElement | null>, onWheel: (e: WheelEvent) => void | false) {
  const latest = useRef(onWheel);
  latest.current = onWheel;
  useEffect(() => {
    const element = canvas.current;
    const listener = (e: Event) => {
      if (latest.current(e as WheelEvent) !== false) e.preventDefault();
    };
    element?.addEventListener("wheel", listener, { passive: false });
    return () => element?.removeEventListener("wheel", listener);
  }, [canvas]);
}
