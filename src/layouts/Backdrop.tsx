// What lies behind the panels: a plain colour, a gradient, the blurred cover,
// a visualiser or a moving picture.

import { useEffect, useRef, useState } from "react";
import { cx } from "@/components/base";
import { usePhone } from "@/hooks/usePhone";
import { coverUrl } from "@/services/format";
import { usePlayer } from "@/stores/player";
import { useSettings } from "@/stores/settings";
import type { VisualizerStyle } from "@/themes/appearance";
import { isLight } from "@/themes/apply";
import type { SceneId } from "@/visualizers/scenes";
import { Visualizer } from "@/visualizers/Visualizer";

const DRIFT = [
  { transform: "scale(1.25) translate(-3%, -2%) rotate(0deg)" },
  { transform: "scale(1.4) translate(3%, 3%) rotate(6deg)" },
];
const DRIFT_STEP = 80;

/**
 * Lets an element drift while music plays. It moves a pixel or two a second,
 * so it is moved a dozen times a second by hand. A normal animation would
 * redraw the whole window at the full rate of the screen, up to 240 times.
 */
function useDrift<T extends HTMLElement>(moving: boolean) {
  const target = useRef<T>(null);
  const animation = useRef<Animation>(null);
  const playing = usePlayer((s) => s.moving);
  useEffect(() => {
    if (!moving || window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const drift = target.current!.animate(DRIFT, { duration: 48_000, easing: "ease-in-out", iterations: Infinity, direction: "alternate" });
    drift.pause();
    drift.currentTime = 0;
    animation.current = drift;
    return () => {
      animation.current = null;
      drift.cancel();
    };
  }, [moving]);
  useEffect(() => {
    if (!moving || !playing) return;
    const timer = setInterval(() => {
      const drift = animation.current;
      if (drift && !document.hidden) drift.currentTime = Number(drift.currentTime) + DRIFT_STEP;
    }, DRIFT_STEP);
    return () => clearInterval(timer);
  }, [moving, playing]);
  return target;
}

/** The cover, enlarged and blurred, fading over when the song changes. */
export function ArtworkBackdrop({ moving, strength = 1 }: { moving: boolean; strength?: number }) {
  const art = usePlayer((s) => s.track?.art ?? null);
  // The smallest version is plenty: it is about to be blurred anyway.
  const url = coverUrl(art, "s");
  const [layers, setLayers] = useState<{ url: string; image: HTMLImageElement }[]>([]);
  useEffect(() => {
    if (!url) return setLayers([]);
    const image = new Image();
    image.onload = () => setLayers((old) => (old.at(-1)?.url === url ? old : [...old.slice(-1), { url, image }]));
    image.src = url;
    return () => {
      image.onload = null;
    };
  }, [url]);
  const light = useSettings((s) => isLight(s.appearance));
  return (
    <div className="absolute inset-0 overflow-hidden" style={{ opacity: (light ? 0.5 : 0.75) * strength }}>
      {layers.map((layer) => (
        <SoftCover key={layer.url} image={layer.image} light={light} moving={moving} />
      ))}
    </div>
  );
}

/**
 * The cover is blurred once, as a tiny picture that is then stretched. A CSS
 * blur over the whole window would be computed again for every frame it moves.
 */
function SoftCover({ image, light, moving }: { image: HTMLImageElement; light: boolean; moving: boolean }) {
  const canvas = useDrift<HTMLCanvasElement>(moving);
  useEffect(() => {
    const ctx = canvas.current!.getContext("2d")!;
    // Pale covers are toned down so that text on top stays readable.
    ctx.filter = `blur(${SOFT / 14}px) saturate(1.5) brightness(${light ? 1.2 : 0.62})`;
    // Larger than the canvas, so that the blur has no dark edges.
    ctx.drawImage(image, -SOFT * 0.2, -SOFT * 0.2, SOFT * 1.4, SOFT * 1.4);
  }, [canvas, image, light]);
  useEffect(() => {
    canvas.current!.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 900, easing: "ease-out" });
  }, [canvas]);
  return <canvas ref={canvas} width={SOFT} height={SOFT} className="absolute inset-0 size-full scale-125" />;
}

const SOFT = 96;

export function GradientBackdrop({ colors, moving }: { colors: [string, string]; moving: boolean }) {
  const target = useDrift<HTMLDivElement>(moving);
  return (
    <div
      ref={target}
      className="absolute -inset-[20%]"
      style={{ background: `radial-gradient(60% 55% at 22% 18%, ${colors[0]}, transparent 70%), radial-gradient(58% 60% at 82% 84%, ${colors[1]}, transparent 72%)` }}
    />
  );
}

export function ReactiveBackdrop({ style }: { style: VisualizerStyle }) {
  return <Visualizer style={style} scale={0.32} className="absolute inset-0 size-full" />;
}

export function SceneBackdrop({ scene, moving }: { scene: SceneId; moving: boolean }) {
  return <Visualizer style={scene} ambient={moving} className="absolute inset-0 size-full" />;
}

export function Backdrop() {
  const a = useSettings((s) => s.appearance);
  const covered = a.windowMaterial === "none";
  // Glass panes dim what is behind them, so the picture itself can stay clear.
  // On phones the pages lie on the picture directly.
  const phone = usePhone();
  const glass = a.interface === "glass" && a.transparency && !phone;
  const moving = a.effects.backgroundMotion && a.motion !== "off";
  const kind = a.background;
  return (
    <div aria-hidden className="fixed inset-0 -z-10 overflow-hidden" style={{ background: covered ? "var(--base)" : "color-mix(in srgb, var(--base) 45%, transparent)" }}>
      {/* With window glass the picture only tints what shows through. */}
      <div className={cx("absolute inset-0", !covered && "opacity-40")}>
        {kind === "gradient" && <GradientBackdrop colors={a.gradient} moving={moving} />}
        {kind === "artwork" && <ArtworkBackdrop moving={moving} />}
        {kind === "scene" && <SceneBackdrop scene={a.backgroundScene} moving={moving} />}
        {kind === "reactive" && <div className="absolute inset-0 opacity-80"><ReactiveBackdrop style={a.backgroundVisualizer} /></div>}
      </div>
      {/* Keeps text readable whatever the picture looks like. */}
      {kind !== "plain" && <div className={cx("absolute inset-0", !covered || glass ? "bg-base/15" : kind === "scene" ? (phone && a.interface === "glass" ? "bg-base/60" : "bg-base/40") : "bg-base/45")} />}
    </div>
  );
}
