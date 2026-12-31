// The full Now Playing screen.

import { getCurrentWindow } from "@tauri-apps/api/window";
import { ChevronDown, Ellipsis, Heart, ListMusic, Maximize2, Minimize2, Palette, PictureInPicture2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Badge, Cover, cx, IconButton } from "@/components/base";
import { EmbedSlot } from "@/components/Embed";
import { PlayButton, RepeatButton, SeekBar, ShuffleButton, SkipButtons, SpeedButton, Volume } from "@/components/Transport";
import { usePhone, useUpright } from "@/hooks/usePhone";
import { useAsync } from "@/hooks/useAsync";
import { t, useLanguage } from "@/i18n";
import { ArtworkBackdrop, ReactiveBackdrop, SceneBackdrop } from "@/layouts/Backdrop";
import { WindowButtons } from "@/layouts/TopBar";
import { toggleFavorite, trackMenu } from "@/services/actions";
import { api } from "@/services/api";
import { streamFacts } from "@/services/format";
import { currentLine, type LyricLine, parseLyrics } from "@/services/lyrics";
import { act, usePlayer, usePosition } from "@/stores/player";
import { isMobile, patchAppearance, useSettings } from "@/stores/settings";
import { openMenu, openMenuBelow, useUi } from "@/stores/ui";
import { VISUALIZERS } from "@/themes/appearance";
import { Visualizer } from "@/visualizers/Visualizer";

async function setFullscreen(on: boolean): Promise<void> {
  await getCurrentWindow().setFullscreen(on);
  useUi.setState({ fullscreen: on });
}

export function closeNowPlaying(): void {
  if (useUi.getState().fullscreen) void setFullscreen(false);
  useUi.setState({ nowPlaying: false });
}

export const toggleFullscreen = () => void setFullscreen(!useUi.getState().fullscreen);

export default function NowPlaying() {
  useLanguage();
  const { track, info, embed } = usePlayer();
  const embedded = embed !== null;
  const a = useSettings((s) => s.appearance);
  const fullscreen = useUi((s) => s.fullscreen);
  const look = a.nowPlaying;
  const glass = a.interface !== "classic";
  const islands = a.interface === "islands" && !fullscreen;
  const id = track?.provider === "local" ? track.id : null;
  const lyrics = useAsync(async () => (look.lyrics && id ? parseLyrics((await api.lyrics(id)) ?? "") : []), [id, look.lyrics]);
  const lines = lyrics.data ?? [];
  const phone = usePhone();
  const upright = useUpright();
  const center = upright || (look.layout === "center" && lines.length === 0);
  const moving = a.effects.backgroundMotion && a.motion !== "off";
  // A ring belongs around a disc; there is no second one beside it.
  const ringed = look.visualizer === "ring" && look.cover === "disc";
  const visualizer = ringed || embedded ? "none" : look.visualizer;

  const chooseLook = (e: React.MouseEvent) => {
    const tick = (on: boolean) => (on ? "  ✓" : "");
    openMenuBelow(e.currentTarget, [
      {
        label: t("Visualizer"),
        items: [{ id: "none", name: "None" } as const, ...VISUALIZERS].map((v) => ({
          label: t(v.name) + tick(look.visualizer === v.id),
          run: () => patchAppearance({ nowPlaying: { visualizer: v.id } }),
        })),
      },
      {
        label: t("Background"),
        items: ([["artwork", "Cover art"], ["reactive", "Moves with the music"], ["scene", "Scene"], ["plain", "Plain"]] as const).map(([id, name]) => ({
          label: t(name) + tick(look.background === id),
          run: () => patchAppearance({ nowPlaying: { background: id } }),
        })),
      },
      {
        label: t("Cover"),
        items: ([["square", "Square"], ["disc", "Turning disc"]] as const).map(([id, name]) => ({
          label: t(name) + tick(look.cover === id),
          run: () => patchAppearance({ nowPlaying: { cover: id } }),
        })),
      },
      {
        label: t("Layout"),
        items: ([["side", "Side by side"], ["center", "Centered"]] as const).map(([id, name]) => ({
          label: t(name) + tick(look.layout === id),
          run: () => patchAppearance({ nowPlaying: { layout: id } }),
        })),
      },
      { label: t("Show audio quality") + tick(look.quality), run: () => patchAppearance({ nowPlaying: { quality: !look.quality } }) },
      { label: t("Show lyrics") + tick(look.lyrics), run: () => patchAppearance({ nowPlaying: { lyrics: !look.lyrics } }) },
    ]);
  };

  return (
    <section
      aria-label={t("Now playing")}
      data-island={islands ? "playing" : undefined}
      data-cover={fullscreen ? "" : undefined}
      className={cx("rise-in fixed z-40 flex flex-col overflow-hidden bg-base", islands ? "rimmed island inset-x-[max(1.75rem,calc(50%-40rem))] inset-y-[max(1.75rem,calc(50%-26rem))] rounded-xl" : "inset-0")}
    >
      <div aria-hidden className="absolute inset-0">
        {look.background === "artwork" && <ArtworkBackdrop moving={moving} strength={1.2} />}
        {look.background === "reactive" && <ReactiveBackdrop style={a.backgroundVisualizer} />}
        {look.background === "scene" && <SceneBackdrop scene={a.backgroundScene} moving={moving} />}
        {look.background !== "plain" && <div className={cx("absolute inset-0 bg-gradient-to-t", glass ? "from-base/60 via-base/25 to-base/35" : "from-base/90 via-base/45 to-base/55")} />}
      </div>

      <header data-tauri-drag-region className="relative z-10 mt-(--safe-top) flex h-12 shrink-0 items-center gap-1 pl-2">
        <IconButton label={t("Back to the app")} onClick={closeNowPlaying}><ChevronDown className="size-5" /></IconButton>
        <div data-tauri-drag-region className="h-full flex-1" />
        <IconButton label={t("Change how this looks")} onClick={chooseLook}><Palette className="size-4.5" /></IconButton>
        {!isMobile() && <>
        <IconButton label={t("Mini player")} onClick={() => act(api.toggleMiniPlayer())}><PictureInPicture2 className="size-4.5" /></IconButton>
        <IconButton label={fullscreen ? t("Leave full screen") : t("Full screen")} onClick={toggleFullscreen}>
          {fullscreen ? <Minimize2 className="size-4.5" /> : <Maximize2 className="size-4.5" />}
        </IconButton>
        </>}
        {phone && <IconButton size={42} label={t("Queue")} onClick={() => useUi.setState({ queueOpen: true })}><ListMusic className="size-5" /></IconButton>}
        {!fullscreen && <WindowButtons />}
      </header>

      <div className={cx("relative z-10 grid min-h-0 flex-1 items-center gap-x-[5vw] gap-y-6 px-[6vw]", center ? "place-items-center" : "grid-cols-[minmax(0,5fr)_minmax(0,6fr)]")}>
        <div className={cx("flex min-h-0 w-full justify-center", center && "flex-col items-center gap-7")}>
          {embedded ? (
            <EmbedSlot level={41} className={cx("aspect-video max-h-[56vh] min-h-52", center ? "w-[min(88vw,60rem)]" : "w-full")} />
          ) : (
            <Artwork ringed={ringed} upright={upright} small={upright && lines.length > 0} />
          )}
          {center && track && <Title center />}
          {upright && lines.length > 0 && <Lyrics lines={lines} />}
        </div>
        {!center && (
          <div className="flex h-full min-h-0 flex-col justify-center gap-6 py-4">
            {track ? <Title /> : <p className="text-xl text-dim">{t("Nothing playing")}</p>}
            {lines.length > 0 ? <Lyrics lines={lines} /> : visualizer !== "none" && <Visualizer style={visualizer} scale={0.6} className={cx("w-full rounded-lg", VISUALIZERS.find((v) => v.id === visualizer)?.shader || visualizer === "ring" ? "h-[34vh]" : "h-[24vh]")} />}
          </div>
        )}
      </div>
      {center && visualizer !== "none" && (
        <Visualizer style={visualizer} scale={0.5} className="pointer-events-none absolute inset-x-0 bottom-28 h-[22vh] w-full opacity-45 [mask-image:linear-gradient(transparent,black_25%,black_80%,transparent)]" />
      )}

      <footer className={cx("relative z-10 mx-auto w-full max-w-5xl shrink-0 px-8 pt-3", glass ? "glass pane floating mb-6 w-[calc(100%-1.5rem)]! pt-4! pb-4 max-[699px]:mb-[calc(0.75rem+var(--safe-bottom))] max-[699px]:px-5" : "pb-7 max-[699px]:px-5 max-[699px]:pb-[calc(1.5rem+var(--safe-bottom))]")}>
        <SeekBar />
        <div className="mt-2 grid grid-cols-[1fr_auto_1fr] items-center max-[699px]:mt-4 max-[699px]:grid-cols-2 max-[699px]:gap-y-3">
          <div className="flex min-w-0 items-center gap-1.5">
            {track && (
              <>
                <IconButton label={track.favorite ? t("Remove from favorites") : t("Add to favorites")} active={track.favorite} onClick={() => toggleFavorite(track)}>
                  <Heart className={cx("size-5", track.favorite && "fill-current")} />
                </IconButton>
                <IconButton label={t("More")} onClick={(e) => openMenu(e, trackMenu([track], { tracks: { type: "list", tracks: [track] }, index: 0 }))}><Ellipsis className="size-5" /></IconButton>
              </>
            )}
            {look.quality && info && (
              <span className="ml-1 hidden gap-1 lg:flex">
                {streamFacts(info).slice(0, 4).map((fact, i) => <Badge key={fact} strong={i < 2 && info.lossless}>{fact}</Badge>)}
              </span>
            )}
          </div>
          <div className="flex items-center gap-3 max-[699px]:order-first max-[699px]:col-span-2 max-[699px]:justify-between">
            <ShuffleButton size={40} />
            <SkipButtons size={44}><PlayButton size={60} /></SkipButtons>
            <RepeatButton size={40} />
          </div>
          <div className="flex items-center justify-end gap-1">
            <SpeedButton />
            {!isMobile() && <Volume className="w-40" />}
          </div>
        </div>
      </footer>
    </section>
  );
}

function Title({ center }: { center?: boolean }) {
  const track = usePlayer((s) => s.track)!;
  return (
    <div className={cx("selectable min-w-0", center && "text-center")}>
      <h1 className="line-clamp-2 text-[clamp(1.6rem,3.6vw,3.2rem)] leading-[1.1] font-bold tracking-tight text-balance">{track.title}</h1>
      <p className="mt-2 truncate text-[clamp(1rem,1.5vw,1.35rem)] text-dim">{[track.artist, track.album].filter(Boolean).join(" · ")}</p>
    </div>
  );
}

function Artwork({ ringed, upright, small }: { ringed: boolean; upright: boolean; small: boolean }) {
  const art = usePlayer((s) => s.track?.art ?? null);
  const moving = usePlayer((s) => s.moving);
  const { effects, nowPlaying, motion } = useSettings((s) => s.appearance);
  const disc = nowPlaying.cover === "disc";
  return (
    <div className={cx("relative aspect-square", upright ? (small ? "w-[min(38vw,22dvh)]" : ringed ? "w-[min(62vw,36dvh)]" : "w-[min(84vw,46dvh)]") : ringed ? "w-[min(31vw,46vh)]" : "w-[min(38vw,56vh)]")}>
      {ringed && <Visualizer style="ring" className="pointer-events-none absolute -inset-[21%] size-[142%]" />}
      {effects.artworkGlow && (
        <div aria-hidden className={cx("absolute inset-[4%] translate-y-[5%] bg-accent opacity-35 blur-3xl", disc && "rounded-full")} />
      )}
      <Cover
        art={art}
        size="l"
        className={cx("relative size-full shadow-2xl shadow-black/40", disc ? "rounded-full" : "rounded-xl", disc && motion !== "off" && "spin-slow")}
      />
      {disc && (
        <>
          <style>{`.spin-slow{animation-play-state:${moving ? "running" : "paused"}}`}</style>
          {/* Grooves and the hole of a record. */}
          <div aria-hidden className="absolute inset-0 rounded-full" style={{ background: "repeating-radial-gradient(circle, transparent 0 5px, rgb(0 0 0 / .07) 5px 6px)" }} />
          <div aria-hidden className="absolute inset-[46%] rounded-full border border-line bg-base" />
        </>
      )}
    </div>
  );
}

function Lyrics({ lines }: { lines: LyricLine[] }) {
  const position = usePosition(200);
  const box = useRef<HTMLDivElement>(null);
  const timed = lines[0]?.secs !== null;
  const now = timed ? currentLine(lines, position + 0.15) : -1;
  // Scrolling by hand wins for a few seconds.
  const [touched, setTouched] = useState(0);
  useEffect(() => {
    if (now < 0 || Date.now() - touched < 4000) return;
    box.current?.children[now]?.scrollIntoView({ block: "center", behavior: "smooth" });
  }, [now, touched]);
  return (
    <div
      ref={box}
      onWheel={() => setTouched(Date.now())}
      onTouchMove={() => setTouched(Date.now())}
      className="selectable max-h-[46vh] overflow-y-auto pr-4 max-[699px]:max-h-[34dvh] [mask-image:linear-gradient(transparent,black_12%,black_88%,transparent)] [scrollbar-width:none]"
    >
      {lines.map((line, i) => (
        <p
          key={i}
          onClick={() => line.secs !== null && act(api.seek(line.secs))}
          className={cx("min-h-5 py-1.5 text-[clamp(1.05rem,1.7vw,1.5rem)] leading-snug font-semibold transition-colors duration-300", timed ? (i === now ? "text-text" : "text-faint hover:text-dim") : "font-normal! text-dim")}
        >
          {line.text}
        </p>
      ))}
    </div>
  );
}
