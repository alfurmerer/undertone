// The floating mini-player: four shapes over real window glass.

import { CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu } from "@tauri-apps/api/menu";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Ellipsis, Heart, Maximize2, X } from "lucide-react";
import { type ReactNode, useEffect } from "react";
import { Cover, cx, IconButton } from "@/components/base";
import { PlayButton, SeekBar, SkipButtons } from "@/components/Transport";
import { t, useLanguage } from "@/i18n";
import { toggleFavorite } from "@/services/actions";
import { api } from "@/services/api";
import { act, usePlayer, usePosition } from "@/stores/player";
import { patchAppearance, useSettings } from "@/stores/settings";
import { type Appearance, VISUALIZERS } from "@/themes/appearance";
import { Visualizer } from "@/visualizers/Visualizer";

type Style = Appearance["mini"]["style"];

const SHAPES: Record<Style, { name: string; width: number; height: number; fills: boolean }> = {
  bar: { name: "Bar", width: 392, height: 96, fills: true },
  card: { name: "Card", width: 264, height: 356, fills: true },
  // A circle leaves corners empty, where window glass would show.
  disc: { name: "Disc", width: 236, height: 236, fills: false },
  strip: { name: "Strip", width: 520, height: 52, fills: true },
};

/** A menu drawn by Windows, because ours would not fit in this window. */
async function openOptions(): Promise<void> {
  const { mini } = useSettings.getState().appearance;
  const choice = (text: string, checked: boolean, patch: Partial<Appearance["mini"]>) =>
    CheckMenuItem.new({ text, checked, action: () => patchAppearance({ mini: patch }) });
  const shapes = await Promise.all((Object.keys(SHAPES) as Style[]).map((id) => choice(t(SHAPES[id].name), mini.style === id, { style: id })));
  const visuals = await Promise.all([
    choice(t("None"), mini.visualizer === "none", { visualizer: "none" }),
    ...VISUALIZERS.map((v) => choice(t(v.name), mini.visualizer === v.id, { visualizer: v.id })),
  ]);
  const menu = await Menu.new({
    items: [
      await Submenu.new({ text: t("Shape"), items: shapes }),
      await Submenu.new({ text: t("Visualizer"), items: visuals }),
      await choice(t("Glass"), mini.glass, { glass: !mini.glass }),
      await choice(t("Always on top"), mini.onTop, { onTop: !mini.onTop }),
      await PredefinedMenuItem.new({ item: "Separator" }),
      await MenuItem.new({ text: t("Open Undertone"), action: () => act(api.openMainWindow()) }),
      await MenuItem.new({ text: t("Close mini player"), action: () => void getCurrentWindow().close() }),
    ],
  });
  await menu.popup();
}

export function MiniPlayer() {
  useLanguage();
  const { style, glass, onTop, tint, visualizer } = useSettings((s) => s.appearance.mini);
  const shape = SHAPES[style];
  const blurred = glass && shape.fills;
  useEffect(() => {
    act(api.layoutMiniPlayer(shape.width, shape.height, blurred, onTop));
  }, [shape, blurred, onTop]);

  const Shape = { bar: Bar, card: Card, disc: Disc, strip: Strip }[style];
  const strength = blurred ? tint : Math.max(tint, 78);
  return (
    <div
      data-tauri-drag-region
      onWheel={(e) => act(api.changeVolume(e.deltaY < 0 ? 0.04 : -0.04))}
      onDoubleClick={() => act(api.openMainWindow())}
      onContextMenu={(e) => {
        e.preventDefault();
        void openOptions();
      }}
      className={cx("mini group/mini relative size-full overflow-hidden", style === "disc" ? "rounded-full" : "rounded-lg")}
      style={{ background: `color-mix(in srgb, var(--base) ${strength}%, transparent)` }}
    >
      {visualizer !== "none" && style !== "disc" && (
        <Visualizer
          style={visualizer}
          scale={0.7}
          className={cx("pointer-events-none absolute inset-0 size-full", style === "card" ? "top-auto! h-[46%]! opacity-35 [mask-image:linear-gradient(transparent,black_40%)]" : "opacity-30")}
        />
      )}
      {/* The light edge that makes glass read as glass. */}
      <div aria-hidden className={cx("rimmed pointer-events-none absolute inset-0 z-20 border border-white/12 in-data-[interface=glass]:border-transparent", style === "disc" ? "rounded-full" : "rounded-lg")} />
      <Shape />
    </div>
  );
}

function useSong() {
  const track = usePlayer((s) => s.track);
  return { track, title: track?.title ?? t("Nothing playing"), artist: track?.artist ?? "Undertone" };
}

/** Buttons that only appear under the pointer. */
function Corner({ className, children }: { className?: string; children?: ReactNode }) {
  return (
    <div className={cx("flex opacity-0 transition-opacity group-hover/mini:opacity-100 focus-within:opacity-100", className)}>
      {children}
      <IconButton size={24} label={t("Options")} onClick={() => void openOptions()}><Ellipsis className="size-3.5" /></IconButton>
      <IconButton size={24} label={t("Open Undertone")} onClick={() => act(api.openMainWindow())}><Maximize2 className="size-3" /></IconButton>
      <IconButton size={24} label={t("Close mini player")} onClick={() => void getCurrentWindow().close()}><X className="size-3.5" /></IconButton>
    </div>
  );
}

function Like() {
  const track = usePlayer((s) => s.track);
  if (!track) return null;
  return (
    <IconButton size={28} label={track.favorite ? t("Remove from favorites") : t("Add to favorites")} active={track.favorite} onClick={() => toggleFavorite(track)}>
      <Heart className={cx("size-4", track.favorite && "fill-current")} />
    </IconButton>
  );
}

/** A hairline along the bottom that shows how far the song is. */
function Progress() {
  const position = usePosition(500);
  const total = usePlayer((s) => s.durationSecs);
  if (!total) return null;
  return <div aria-hidden className="absolute bottom-0 left-0 h-0.5 bg-accent" style={{ width: `${(position / total) * 100}%` }} />;
}

// Text does not take part in dragging by itself, so it carries the marker too.
const drag = { "data-tauri-drag-region": true };

function Bar() {
  const { track, title, artist } = useSong();
  return (
    <div {...drag} className="relative z-10 flex size-full items-center gap-3.5 p-2.5 pr-3">
      <Cover art={track?.art ?? null} size="m" className="pointer-events-none size-19 rounded-md shadow-lg shadow-black/30" />
      <div {...drag} className="min-w-0 flex-1">
        <div {...drag} className="flex items-start">
          <div {...drag} className="min-w-0 flex-1">
            <p {...drag} className="truncate leading-tight font-semibold">{title}</p>
            <p {...drag} className="truncate text-[13px] text-dim">{artist}</p>
          </div>
          <Corner className="-mr-1" />
        </div>
        <div {...drag} className="mt-0.5 flex items-center gap-0.5">
          <SkipButtons size={30}><PlayButton size={32} /></SkipButtons>
          <Like />
          <SeekBar times={false} className="ml-1.5 min-w-0 flex-1" />
        </div>
      </div>
    </div>
  );
}

function Card() {
  const { track, title, artist } = useSong();
  return (
    <div {...drag} className="relative z-10 flex size-full flex-col p-2.5">
      <div {...drag} className="relative">
        <Cover art={track?.art ?? null} size="m" className="pointer-events-none aspect-square w-full rounded-md shadow-xl shadow-black/30" />
        <Corner className="absolute top-1.5 right-1.5 rounded-full bg-black/55 text-white [&_button]:text-white!" />
      </div>
      <div {...drag} className="mt-2.5 flex items-center px-1">
        <div {...drag} className="min-w-0 flex-1">
          <p {...drag} className="truncate leading-tight font-semibold">{title}</p>
          <p {...drag} className="truncate text-[13px] text-dim">{artist}</p>
        </div>
        <Like />
      </div>
      <div {...drag} className="mt-auto flex items-center gap-1 px-0.5">
        <SkipButtons size={30}><PlayButton size={34} /></SkipButtons>
        <SeekBar times={false} className="ml-1 min-w-0 flex-1" />
      </div>
    </div>
  );
}

function Disc() {
  const { track, title, artist } = useSong();
  const moving = usePlayer((s) => s.moving);
  const { mini, motion } = useSettings((s) => s.appearance);
  const position = usePosition(500);
  const total = usePlayer((s) => s.durationSecs);
  const around = 2 * Math.PI * 80;
  return (
    <div {...drag} className="relative grid size-full place-items-center">
      {mini.visualizer !== "none" && <Visualizer style={mini.visualizer} scale={0.8} className="pointer-events-none absolute inset-0 size-full" />}
      <div {...drag} className="relative grid size-[158px] place-items-center overflow-hidden rounded-full shadow-xl shadow-black/40">
        <div className={cx("pointer-events-none absolute inset-0", motion !== "off" && "spin-slow")} style={{ animationPlayState: moving ? "running" : "paused" }}>
          <Cover art={track?.art ?? null} size="m" className="size-full" />
        </div>
        <div {...drag} className="absolute inset-0 flex flex-col items-center justify-center gap-1 bg-black/60 px-4 text-white opacity-0 transition-opacity group-hover/mini:opacity-100 focus-within:opacity-100">
          <p {...drag} className="max-w-full truncate text-[13px] font-semibold">{title}</p>
          <div {...drag} className="flex items-center [&_button]:not-first:not-last:mx-0.5 [&>button]:text-white!">
            <SkipButtons size={28}><PlayButton size={38} className="text-ink!" /></SkipButtons>
          </div>
          <p {...drag} className="max-w-[110px] truncate text-[11px] opacity-80">{artist}</p>
          <Corner className="-mb-1 [&_button]:text-white!" />
        </div>
      </div>
      {!!total && (
        <svg aria-hidden viewBox="0 0 164 164" className="pointer-events-none absolute size-[164px] -rotate-90">
          <circle cx="82" cy="82" r="80" fill="none" stroke="var(--accent)" strokeWidth="2" strokeLinecap="round" strokeDasharray={around} strokeDashoffset={around * (1 - position / total)} />
        </svg>
      )}
    </div>
  );
}

function Strip() {
  const { track, title, artist } = useSong();
  return (
    <div {...drag} className="relative z-10 flex size-full items-center gap-2.5 pr-2 pl-1.5">
      <Cover art={track?.art ?? null} size="s" className="pointer-events-none size-10 rounded-md" />
      <SkipButtons size={28}><PlayButton size={30} /></SkipButtons>
      <p {...drag} className="min-w-0 flex-1 truncate">
        <span className="pointer-events-none font-semibold">{title}</span>
        <span className="pointer-events-none text-dim">{artist && `  ·  ${artist}`}</span>
      </p>
      <Like />
      <Corner />
      <Progress />
    </div>
  );
}
