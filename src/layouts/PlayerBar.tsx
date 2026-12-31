import { ChevronUp, Heart, ListMusic, SlidersVertical } from "lucide-react";
import { Badge, Cover, cx, IconButton } from "@/components/base";
import { PlayButton, RepeatButton, SeekBar, ShuffleButton, SkipButtons, SpeedButton, Volume } from "@/components/Transport";
import { t, useLanguage } from "@/i18n";
import { toggleFavorite, trackMenu } from "@/services/actions";
import { kilo, streamFacts } from "@/services/format";
import { go } from "@/stores/nav";
import { usePlayer } from "@/stores/player";
import { useSettings } from "@/stores/settings";
import { openMenu, useUi } from "@/stores/ui";
import { Visualizer } from "@/visualizers/Visualizer";

export function PlayerBar() {
  useLanguage();
  const { track, info, embed } = usePlayer();
  const queueOpen = useUi((s) => s.queueOpen);
  const { layout, playerBar, effects, interface: material } = useSettings((s) => s.appearance);
  const glass = material === "glass";
  const equalizer = useSettings((s) => s.settings.audio.equalizer.enabled);
  const compact = layout === "compact";
  const facts = info ? streamFacts(info) : [];
  const openNowPlaying = () => useUi.setState({ nowPlaying: true });

  return (
    <footer
      aria-label={t("Player")}
      className={cx("glass pane @container relative z-20 shrink-0 overflow-hidden", material === "islands" ? "floating" : playerBar === "docked" ? "-mx-2.5 -mb-2.5 rounded-none! border-x-0! border-b-0!" : glass && "floating mx-[clamp(0px,4vw,72px)]")}
    >
      {effects.barVisualizer && (
        <Visualizer style="wave" className="pointer-events-none absolute inset-0 size-full opacity-25" />
      )}
      <div className={cx("relative grid grid-cols-[minmax(0,1fr)_auto] items-center gap-4 @2xl:grid-cols-[minmax(0,1fr)_minmax(280px,1.5fr)_minmax(0,1fr)]", compact ? "h-16 px-3" : "h-22 px-4")}>
        <div className="flex min-w-0 items-center gap-3">
          <button
            type="button"
            onClick={openNowPlaying}
            disabled={!track}
            aria-label={t("Open now playing")}
            className="group/art relative shrink-0 rounded-md"
          >
            <Cover art={track?.art ?? null} size="s" className={cx("rounded-md", compact ? "size-11" : "size-15")} />
            {track && <span className="absolute inset-0 grid place-items-center rounded-md bg-black/50 text-white opacity-0 transition-opacity group-hover/art:opacity-100"><ChevronUp className="size-5" /></span>}
          </button>
          <div
            className="min-w-0"
            onContextMenu={(e) => {
              if (!track) return;
              e.preventDefault();
              openMenu(e, trackMenu([track], { tracks: { type: "list", tracks: [track] }, index: 0 }));
            }}
          >
            <button type="button" onClick={openNowPlaying} disabled={!track} className="block max-w-full truncate text-left font-semibold">
              {track?.title ?? t("Nothing playing")}
            </button>
            <p className="truncate text-[13px] text-dim">{track ? track.artist || t("Unknown artist") : t("Pick a song to start")}</p>
          </div>
          {track && (
            <IconButton label={track.favorite ? t("Remove from favorites") : t("Add to favorites")} active={track.favorite} onClick={() => toggleFavorite(track)}>
              <Heart className={cx("size-4.5", track.favorite && "fill-current")} />
            </IconButton>
          )}
        </div>

        <div className={cx("flex min-w-0 items-center", compact ? "gap-3" : "flex-col gap-1")}>
          <div className="flex items-center justify-center gap-1.5">
            <span className="hidden @2xl:contents"><ShuffleButton /></span>
            <SkipButtons><PlayButton size={compact ? 36 : 40} /></SkipButtons>
            <span className="hidden @2xl:contents"><RepeatButton /></span>
          </div>
          <SeekBar className="hidden w-full @2xl:flex" />
        </div>

        <div className="hidden min-w-0 items-center justify-end gap-0.5 @2xl:flex">
          {info && (
            <span className="mr-1 hidden @5xl:block">
              <Badge strong={info.lossless} title={facts.join(" · ")}>{info.codec}{info.lossless && info.bitDepth ? ` ${info.bitDepth}/${kilo(info.sampleRate)}` : info.bitrateKbps ? ` ${info.bitrateKbps}` : ""}</Badge>
            </span>
          )}
          <span className="hidden @4xl:contents"><SpeedButton /></span>
          <span className="hidden @4xl:contents"><IconButton label={t("Equalizer")} active={equalizer} onClick={() => go({ page: "equalizer" })}><SlidersVertical className="size-4.5" /></IconButton></span>
          <IconButton label={t("Queue")} active={queueOpen || embed !== null} disabled={embed !== null} onClick={() => useUi.setState({ queueOpen: !queueOpen })}><ListMusic className="size-4.5" /></IconButton>
          <Volume className="w-36" />
        </div>
      </div>
      {/* In a narrow window the seek bar moves to the bottom edge. */}
      <SeekBar times={false} className="px-4 pb-2 @2xl:hidden" />
    </footer>
  );
}
