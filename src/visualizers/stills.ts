// Small still pictures of every visualiser and scene, for choosing one.

import { useEffect, useState } from "react";
import type { VisualizerStyle } from "@/themes/appearance";
import { type Colors, DRAWINGS } from "./canvas";
import { BANDS, emptyFrame, type Frame, POINTS } from "./frames";
import type { SceneId } from "./scenes";
import { isScene, isShader, stills } from "./shaders";
import { useVisualizerColors } from "./Visualizer";

type Style = VisualizerStyle | SceneId;

const [WIDTH, HEIGHT] = [240, 150];

/** A moment of music that never was. */
function sample(): Frame {
  const frame = { ...emptyFrame(), level: 0.45, bass: 0.5, mid: 0.4, treble: 0.35, beat: 0.2 };
  for (let i = 0; i < BANDS; i++) frame.bands[i] = (0.35 + 0.35 * Math.sin(i * 0.9) + 0.2 * Math.sin(i * 2.3)) * (1 - i / BANDS / 2);
  for (let i = 0; i < POINTS; i++) frame.wave[i] = 0.6 * Math.sin(i * 0.33) * Math.sin(i * 0.07);
  return frame;
}

const kept = new Map<string, string>();
/** Scenes bring their own colours, so theirs only depend on the theme. */
const keyOf = (style: Style, c: Colors) => (isScene(style) ? `${style} ${c.light}` : `${style} ${c.accent} ${c.second} ${c.base}`);

function draw(style: Style, colors: Colors): string {
  if (isShader(style)) return stills([style], WIDTH, HEIGHT, sample(), colors).get(style) ?? "";
  const canvas = document.createElement("canvas");
  canvas.width = WIDTH;
  canvas.height = HEIGHT;
  const ctx = canvas.getContext("2d")!;
  ctx.fillStyle = colors.base;
  ctx.fillRect(0, 0, WIDTH, HEIGHT);
  DRAWINGS[style]()(ctx, WIDTH, HEIGHT, sample(), colors, 0.016);
  return canvas.toDataURL("image/webp", 0.85);
}

/** Addresses of the pictures, filled in one by one so that nothing stutters. */
export function useStills(styles: Style[]): Record<string, string> {
  const colors = useVisualizerColors();
  const [, redraw] = useState(0);
  const wanted = styles.map((style) => ({ style, key: keyOf(style, colors) }));
  const missing = wanted.find((w) => !kept.has(w.key));
  useEffect(() => {
    if (!missing) return;
    const timer = setTimeout(() => {
      kept.set(missing.key, draw(missing.style, colors));
      redraw((n) => n + 1);
    }, 16);
    return () => clearTimeout(timer);
  }, [missing?.key]);
  return Object.fromEntries(wanted.map((w) => [w.style, kept.get(w.key) ?? ""]));
}
