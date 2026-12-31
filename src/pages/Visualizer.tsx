// A stage for the visualizers, in the window or over the whole screen.

import { getCurrentWindow } from "@tauri-apps/api/window";
import { Check, Maximize2, Minimize2 } from "lucide-react";
import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { Button, cx, IconButton, Range } from "@/components/base";
import { PageTitle } from "@/components/page";
import { t } from "@/i18n";
import { usePlayer } from "@/stores/player";
import { isMobile, patchAppearance, useSettings } from "@/stores/settings";
import { useUi } from "@/stores/ui";
import { VISUALIZERS } from "@/themes/appearance";
import { useStills } from "@/visualizers/stills";
import { Visualizer } from "@/visualizers/Visualizer";

const STYLES = VISUALIZERS.map((v) => v.id);

export default function VisualizerPage() {
  const { nowPlaying, sensitivity, motion } = useSettings((s) => s.appearance);
  const style = nowPlaying.visualizer === "none" ? "mirror" : nowPlaying.visualizer;
  const pictures = useStills(STYLES);
  const moving = usePlayer((s) => s.moving);
  const embedded = usePlayer((s) => s.embed !== null);
  const full = useUi((s) => s.stage);
  const setFull = (stage: boolean) => useUi.setState({ stage });
  useEffect(() => () => setFull(false), []);
  const hint = motion === "off"
    ? t("Animation is turned off in Settings, under Appearance.")
    : embedded ? t("YouTube's own player keeps its sound to itself, so there is nothing to draw.")
    : !moving ? t("Play something to see it move.") : null;

  return (
    <>
      <PageTitle actions={<Button icon={<Maximize2 className="size-4" />} onClick={() => setFull(true)}>{t("Full screen")}</Button>}>{t("Visualizer")}</PageTitle>
      <div className="glass relative h-[clamp(200px,44vh,560px)] overflow-hidden" onDoubleClick={() => setFull(true)}>
        {!full && <Visualizer style={style} scale={0.6} className="absolute inset-0 size-full" />}
        {hint && <p className="absolute inset-x-0 bottom-0 px-8 pb-5 text-center text-dim">{hint}</p>}
      </div>
      <div role="radiogroup" aria-label={t("Visualizer")} className="mt-5 grid grid-cols-[repeat(auto-fill,minmax(128px,1fr))] gap-3">
        {VISUALIZERS.map((v) => (
          <button key={v.id} type="button" role="radio" aria-checked={v.id === style} onClick={() => patchAppearance({ nowPlaying: { visualizer: v.id } })} className="group/tile text-left text-[13px] font-medium">
            <span className={cx("relative mb-1.5 block aspect-[8/5] overflow-hidden rounded-md border-2 bg-raised bg-cover bg-center transition-colors", v.id === style ? "border-accent" : "border-line group-hover/tile:border-faint")} style={pictures[v.id] ? { backgroundImage: `url("${pictures[v.id]}")` } : undefined}>
              {v.id === style && <span className="absolute right-1.5 bottom-1.5 grid size-5 place-items-center rounded-full bg-accent text-ink"><Check className="size-3.5" strokeWidth={3} /></span>}
            </span>
            <span className={v.id === style ? "text-text" : "text-dim"}>{t(v.name)}</span>
          </button>
        ))}
      </div>
      <label className="mt-6 flex max-w-md items-center gap-4">
        <span className="shrink-0 text-dim">{t("Reaction to the music")}</span>
        <Range label={t("Reaction to the music")} min={20} max={200} step={5} value={sensitivity} onChange={(sensitivity) => patchAppearance({ sensitivity })} />
        <span className="w-11 shrink-0 text-right text-dim tabular-nums">{sensitivity}%</span>
      </label>
      <p className="mt-2 text-[13px] text-faint">{t("Now Playing shows the same visualizer.")}</p>
      {/* Outside the page, whose glass would keep it from covering the window. */}
      {full && createPortal(<Stage onLeave={() => setFull(false)} />, document.body)}
    </>
  );
}

function Stage({ onLeave }: { onLeave: () => void }) {
  const visualizer = useSettings((s) => s.appearance.nowPlaying.visualizer);
  const track = usePlayer((s) => s.track);
  const style = visualizer === "none" ? "mirror" : visualizer;
  // Buttons and the song's name leave when the pointer rests.
  const [awake, setAwake] = useState(true);
  useEffect(() => {
    let timer = 0;
    const wake = () => {
      setAwake(true);
      clearTimeout(timer);
      timer = window.setTimeout(() => setAwake(false), 2600);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" && e.key !== "F11") return;
      e.preventDefault();
      e.stopImmediatePropagation();
      onLeave();
    };
    wake();
    window.addEventListener("pointermove", wake);
    window.addEventListener("pointerdown", wake);
    window.addEventListener("keydown", onKey, true);
    if (!isMobile()) void getCurrentWindow().setFullscreen(true);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("pointermove", wake);
      window.removeEventListener("pointerdown", wake);
      window.removeEventListener("keydown", onKey, true);
      if (!isMobile()) void getCurrentWindow().setFullscreen(false);
    };
  }, []);
  return (
    <div data-cover="" className={cx("fixed inset-0 z-45 bg-base", !awake && "cursor-none")} onDoubleClick={onLeave}>
      <Visualizer style={style} scale={0.6} className="absolute inset-0 size-full" />
      <div className={cx("absolute inset-x-0 bottom-0 flex items-end justify-between gap-6 p-8 pb-[calc(2rem+var(--safe-bottom))] transition-opacity duration-700", !awake && "opacity-0")}>
        <div className="min-w-0">
          <p className="truncate text-2xl font-bold tracking-tight">{track?.title ?? t("Nothing playing")}</p>
          {track && <p className="truncate text-dim">{track.artist}</p>}
        </div>
        <IconButton size={44} label={t("Leave full screen")} onClick={onLeave} className="bg-raised"><Minimize2 className="size-5" /></IconButton>
      </div>
    </div>
  );
}
