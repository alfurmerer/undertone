// Playback controls, shared by the player bar, the Now Playing screen and the
// mini-player.

import {
  Gauge, LoaderCircle, Pause, Play, Repeat, Repeat1, Shuffle, SkipBack, SkipForward, Volume1, Volume2, VolumeX,
} from "lucide-react";
import { useRef, useState } from "react";
import { t } from "@/i18n";
import { api } from "@/services/api";
import { duration } from "@/services/format";
import { act, usePlayer, usePosition } from "@/stores/player";
import { openMenuBelow } from "@/stores/ui";
import { cx, IconButton, Range } from "./base";

export function PlayButton({ size = 42, className }: { size?: number; className?: string }) {
  const state = usePlayer((s) => s.state);
  const empty = usePlayer((s) => !s.track && s.queueLength === 0);
  const playing = state === "playing" || state === "loading";
  const icon = { width: size * 0.45, height: size * 0.45 };
  return (
    <button
      type="button"
      disabled={empty}
      title={playing ? t("Pause") : t("Play")}
      aria-label={playing ? t("Pause") : t("Play")}
      onClick={() => act(api.toggle())}
      style={{ width: size, height: size }}
      className={cx("grid shrink-0 place-items-center rounded-full bg-accent text-ink transition hover:brightness-110 active:scale-95 disabled:opacity-40", className)}
    >
      {state === "loading" ? (
        <LoaderCircle style={icon} className="animate-spin" />
      ) : playing ? (
        <Pause style={icon} className="fill-current" />
      ) : (
        <Play style={icon} className="translate-x-[6%] fill-current" />
      )}
    </button>
  );
}

export function SkipButtons({ size = 36, children }: { size?: number; children: React.ReactNode }) {
  const empty = usePlayer((s) => s.queueLength === 0);
  const icon = { width: size * 0.52, height: size * 0.52 };
  return (
    <>
      <IconButton size={size} label={t("Previous")} disabled={empty} onClick={() => act(api.previous())} className="text-text!"><SkipBack style={icon} className="fill-current" /></IconButton>
      {children}
      <IconButton size={size} label={t("Next")} disabled={empty} onClick={() => act(api.next())} className="text-text!"><SkipForward style={icon} className="fill-current" /></IconButton>
    </>
  );
}

export function ShuffleButton({ size }: { size?: number }) {
  const on = usePlayer((s) => s.shuffle);
  return (
    <IconButton size={size} label={t("Shuffle")} active={on} onClick={() => act(api.setShuffle(!on))}>
      <Shuffle className="size-4.5" />
      {on && <Dot />}
    </IconButton>
  );
}

const NEXT_REPEAT = { off: "all", all: "one", one: "off" } as const;

export function RepeatButton({ size }: { size?: number }) {
  const repeat = usePlayer((s) => s.repeat);
  const label = { off: t("Repeat is off"), all: t("Repeating the queue"), one: t("Repeating this song") }[repeat];
  return (
    <IconButton size={size} label={label} active={repeat !== "off"} onClick={() => act(api.setRepeat(NEXT_REPEAT[repeat]))}>
      {repeat === "one" ? <Repeat1 className="size-4.5" /> : <Repeat className="size-4.5" />}
      {repeat !== "off" && <Dot />}
    </IconButton>
  );
}

/** Marks an active toggle by more than its colour. */
const Dot = () => <span className="absolute bottom-1 left-1/2 size-1 -translate-x-1/2 rounded-full bg-accent" />;

export function SeekBar({ times = true, className }: { times?: boolean; className?: string }) {
  const position = usePosition();
  const total = usePlayer((s) => s.durationSecs);
  const live = usePlayer((s) => s.track?.availability === "live");
  const fixed = usePlayer((s) => s.info?.seekable === false);
  // While dragging, the handle follows the pointer and not the music.
  const [held, setHeld] = useState<number | null>(null);
  const release = useRef<number>(undefined);
  const shown = held ?? position;
  if (live) {
    return (
      <div className={cx("flex items-center gap-2.5 text-[12px] text-dim tabular-nums", className)}>
        <span className="flex items-center gap-1.5 font-semibold text-accent"><span className="size-1.5 rounded-full bg-accent" />{t("Live")}</span>
        <span className="h-1 flex-1 rounded-full bg-line" />
        {times && duration(position * 1000)}
      </div>
    );
  }
  return (
    <div className={cx("flex items-center gap-2.5 text-[12px] text-dim tabular-nums", className)}>
      {times && <span className="w-11 text-right">{duration(shown * 1000)}</span>}
      <Range
        quiet
        label={t("Position")}
        text={duration(shown * 1000)}
        disabled={!total || fixed}
        value={shown}
        max={total ?? 1}
        step={0.5}
        onChange={(v) => {
          clearTimeout(release.current);
          setHeld(v);
        }}
        onCommit={(v) => {
          act(api.seek(v));
          // Hold the spot until the player confirms, or the handle jumps back.
          release.current = window.setTimeout(() => setHeld(null), 250);
        }}
      />
      {times && <span className="w-11">{duration(total ? total * 1000 : null)}</span>}
    </div>
  );
}

export function Volume({ className }: { className?: string }) {
  const { volume, muted } = usePlayer();
  const Icon = muted || volume === 0 ? VolumeX : volume < 0.5 ? Volume1 : Volume2;
  const shown = muted ? 0 : volume;
  return (
    <div
      className={cx("flex items-center", className)}
      onWheel={(e) => act(api.changeVolume(e.deltaY < 0 ? 0.04 : -0.04))}
    >
      <IconButton label={muted ? t("Unmute") : t("Mute")} onClick={() => act(api.setMuted(!muted))}><Icon className="size-4.5" /></IconButton>
      <Range
        quiet
        label={t("Volume")}
        text={`${Math.round(shown * 100)}%`}
        value={Math.round(shown * 100)}
        onChange={(v) => {
          if (muted) act(api.setMuted(false));
          act(api.setVolume(v / 100));
        }}
        className="min-w-0"
      />
    </div>
  );
}

const SPEEDS = [0.5, 0.75, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2];

export function SpeedButton() {
  const speed = usePlayer((s) => s.speed);
  return (
    <IconButton
      label={t("Speed")}
      active={speed !== 1}
      onClick={(e) =>
        openMenuBelow(e.currentTarget, SPEEDS.map((s) => ({ label: `${s}×${s === speed ? "  ✓" : ""}`, run: () => act(api.setSpeed(s)) })))
      }
    >
      {speed === 1 ? <Gauge className="size-4.5" /> : <span className="text-[12px] font-bold">{speed}×</span>}
    </IconButton>
  );
}
