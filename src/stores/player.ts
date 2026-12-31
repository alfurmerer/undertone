import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { create } from "zustand";
import { api, errorText } from "@/services/api";
import type { Snapshot, Tracks } from "@/services/types";
import { useSettings } from "./settings";
import { toast } from "./ui";

export const usePlayer = create<Snapshot>(() => ({
  state: "stopped",
  track: null,
  uid: null,
  positionSecs: 0,
  atMs: 0,
  moving: false,
  durationSecs: null,
  speed: 1,
  volume: 1,
  muted: false,
  shuffle: false,
  repeat: "off",
  queueIndex: null,
  queueLength: 0,
  queueVersion: 0,
  similarTo: null,
  findingSimilar: false,
  info: null,
  embed: null,
  outputDevice: null,
  outputRate: null,
}));

/** The position now, worked out from the last report. */
export function positionOf(s: Snapshot, now = Date.now()): number {
  const secs = s.moving ? s.positionSecs + ((now - s.atMs) / 1000) * s.speed : s.positionSecs;
  return Math.max(0, s.durationSecs ? Math.min(secs, s.durationSecs) : secs);
}

/** The position in seconds, refreshed a few times a second while playing. */
export function usePosition(everyMs = 250): number {
  const [, tick] = useState(0);
  const moving = usePlayer((s) => s.moving);
  usePlayer((s) => s.atMs);
  useEffect(() => {
    if (!moving) return;
    const timer = setInterval(() => {
      if (!document.hidden) tick((n) => n + 1);
    }, everyMs);
    return () => clearInterval(timer);
  }, [moving, everyMs]);
  return positionOf(usePlayer.getState());
}

let paletteFor: string | null = null;

async function loadPalette(art: string | null): Promise<void> {
  if (art === paletteFor) return;
  paletteFor = art;
  const palette = art ? await api.palette(art).catch(() => null) : null;
  // A quicker skip may have asked for another cover meanwhile.
  if (paletteFor === art) useSettings.setState({ palette });
}

export async function initPlayer(first: Snapshot): Promise<void> {
  const accept = (s: Snapshot) => {
    usePlayer.setState(s);
    void loadPalette(s.track?.art ?? null);
  };
  await listen<Snapshot>("player", ({ payload }) => accept(payload));
  accept(first);
}

/** Runs a player call and shows its error, if any. */
export function act(call: Promise<unknown>): void {
  call.catch((e) => toast(errorText(e), "error"));
}

export function playTracks(tracks: Tracks, start = 0, shuffle?: boolean): void {
  act(api.play(tracks, start, shuffle));
}
