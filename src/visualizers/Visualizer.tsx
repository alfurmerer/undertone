import { useEffect, useMemo, useRef } from "react";
import { cx } from "@/components/base";
import { ErrorBoundary } from "@/components/ErrorBoundary";
import { useSettings } from "@/stores/settings";
import type { VisualizerStyle } from "@/themes/appearance";
import { baseColor, isLight } from "@/themes/apply";
import { hue, mix, readable, spectrum } from "@/themes/color";
import { type Colors, DRAWINGS } from "./canvas";
import { approach, emptyFrame, isLive, latest, listen } from "./frames";
import type { SceneId } from "./scenes";
import { createShader, isScene, isShader } from "./shaders";

/** Three colours that go together, from the cover or from the accent. */
export function useVisualizerColors(): Colors {
  const { appearance: a, palette } = useSettings();
  return useMemo(() => {
    const light = isLight(a);
    const base = baseColor(a);
    const fromCover = a.accentSource === "artwork" && palette;
    const accent = fromCover ? palette.accent : a.accent;
    const tones = (fromCover ? palette.colors : a.gradient).filter((c) => c !== accent);
    // Colours too close to the background would be invisible.
    const clear = (c: string, ratio: number) => readable(c, base, ratio);
    if (a.accentSource === "rainbow") return { ...rainbowAt(0, base), base, light };
    return {
      accent: clear(accent, 3.5),
      second: clear(tones[0] ?? mix(accent, "#5b8cff", 0.45), 2.2),
      third: clear(tones[1] ?? mix(accent, "#ff8a5b", 0.45), 2.2),
      base,
      light,
    };
  }, [a, palette]);
}

/** The rainbow a given time into its slow turn around the colour wheel. */
function rainbowAt(ms: number, base: string): Pick<Colors, "accent" | "second" | "third" | "rainbow"> {
  const from = (ms / 90) % 360;
  const clear = (c: string) => readable(c, base, 2.5);
  return { accent: clear(hue(from)), second: clear(hue(from + 75)), third: clear(hue(from + 160)), rainbow: spectrum(from).map(clear) };
}

interface Props {
  style: VisualizerStyle | SceneId;
  className?: string;
  /** Resolution of shader styles, as a share of the area they fill. */
  scale?: number;
  /** Keeps moving gently while there is no music. */
  ambient?: boolean;
}

/**
 * Draws one style. Unless it is ambient, it stops completely while nothing
 * plays, so a paused player costs nothing. A hidden window never draws.
 */
export function Visualizer(props: Props) {
  return (
    <ErrorBoundary silent resetKey={props.style}>
      <Drawing {...props} />
    </ErrorBoundary>
  );
}

/** Scenes have fine detail, so they are drawn nearly as large as they appear,
 *  up to this many points. */
const SCENE_POINTS = 1_000_000;
/** Pictures per second of a scene: with music, and by itself. */
const SCENE_FPS = [40, 24] as const;

function Drawing({ style, className, scale = 0.45, ambient = false }: Props) {
  const holder = useRef<HTMLDivElement>(null);
  const colors = useVisualizerColors();
  const { visualizerFps, sensitivity, motion } = useSettings((s) => s.appearance);
  const now = useRef({ colors, fps: visualizerFps, gain: 1 });
  now.current = { colors, fps: visualizerFps, gain: (sensitivity / 100) * (motion === "subtle" ? 0.6 : 1) };
  const redraw = useRef<() => void>(null);
  // Without animation a scene is a picture, and the other styles have nothing to show.
  const off = motion === "off";
  const still = off && isScene(style);
  useEffect(() => {
    redraw.current?.();
  }, [colors]);

  useEffect(() => {
    if (off && !still) return;
    // A new canvas each time: one whose graphics memory was freed, or that
    // had another kind of context, cannot be used again.
    const element = document.createElement("canvas");
    element.className = "block size-full";
    holder.current!.append(element);
    const shader = isShader(style) ? createShader(element, style) : null;
    const ctx = isShader(style) ? null : element.getContext("2d");
    const draw = isShader(style) ? null : DRAWINGS[style]();
    const scene = isScene(style);
    if (!shader && !ctx) return () => element.remove();

    const frame = emptyFrame();
    let [w, h, handle, timer, last, quietSince] = [0, 0, 0, 0, 0, 0];
    let running = false;
    const paint = (seconds: number) => {
      if (!w || !h) return;
      let { colors } = now.current;
      if (colors.rainbow) colors = { ...colors, ...rainbowAt(performance.now(), colors.base) };
      if (shader) shader.draw(w, h, frame, colors, seconds);
      else {
        ctx!.clearRect(0, 0, w, h);
        draw!(ctx!, w, h, frame, colors, seconds);
      }
    };
    const tick = (at: number) => {
      const seconds = Math.min(0.1, Math.max(0, (at - last) / 1000));
      last = at;
      const live = isLive();
      approach(frame, live ? latest : SILENCE, seconds, now.current.gain);
      paint(seconds);
      if (live) quietSince = at;
      // A second after the music stops, everything has settled.
      else if (!ambient && at - quietSince > 1200) return void (running = false);
      const fps = scene ? Math.min(now.current.fps, SCENE_FPS[live ? 0 : 1]) : now.current.fps;
      // Sleeps until just before the next picture is due, rather than being
      // asked on every refresh of a fast screen.
      timer = window.setTimeout(() => (handle = requestAnimationFrame(tick)), Math.max(0, 1000 / fps - 7));
    };
    const wake = () => {
      if (still || running || document.hidden) return;
      running = true;
      last = quietSince = performance.now();
      handle = requestAnimationFrame(tick);
    };
    const resize = () => {
      const [cw, ch] = [element.clientWidth, element.clientHeight];
      const sharp = Math.min(2, window.devicePixelRatio);
      const factor = scene ? Math.min(sharp, Math.sqrt(SCENE_POINTS / Math.max(1, cw * ch))) : shader ? scale : sharp;
      const [nw, nh] = [Math.round(cw * factor), Math.round(ch * factor)];
      if (nw === w && nh === h) return;
      element.width = w = nw;
      element.height = h = nh;
      if (!running) paint(0);
    };
    redraw.current = () => {
      if (!running) paint(0);
    };
    const watcher = new ResizeObserver(resize);
    watcher.observe(element);
    resize();
    const stopListening = still ? () => undefined : listen(wake);
    const onShow = () => ambient && wake();
    document.addEventListener("visibilitychange", onShow);
    onShow();
    return () => {
      cancelAnimationFrame(handle);
      clearTimeout(timer);
      watcher.disconnect();
      stopListening();
      document.removeEventListener("visibilitychange", onShow);
      redraw.current = null;
      shader?.dispose();
      element.remove();
    };
  }, [style, scale, off, still, ambient]);

  return off && !still ? null : <div ref={holder} aria-hidden className={cx("overflow-hidden", className)} />;
}

const SILENCE = emptyFrame();
