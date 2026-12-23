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

/** React cannot stop the page from scrolling on wheel events, a direct listener can. */
export function useWheel(canvas: RefObject<HTMLCanvasElement | null>, onWheel: (e: WheelEvent) => void) {
  const latest = useRef(onWheel);
  latest.current = onWheel;
  useEffect(() => {
    const element = canvas.current;
    const listener = (e: WheelEvent) => {
      e.preventDefault();
      latest.current(e);
    };
    element?.addEventListener("wheel", listener, { passive: false });
    return () => element?.removeEventListener("wheel", listener);
  }, [canvas]);
}
