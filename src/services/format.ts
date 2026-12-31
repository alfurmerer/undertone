import { t } from "@/i18n";
import type { StreamInfo, Track } from "./types";

export function duration(ms: number | null | undefined): string {
  if (ms == null) return "";
  const total = Math.round(ms / 1000);
  const [h, m, s] = [Math.floor(total / 3600), Math.floor(total / 60) % 60, total % 60];
  const tail = `${h ? String(m).padStart(2, "0") : m}:${String(s).padStart(2, "0")}`;
  return h ? `${h}:${tail}` : tail;
}

/** "3 h 12 min", for whole albums and playlists. */
export function longDuration(ms: number): string {
  const minutes = Math.round(ms / 60_000);
  const h = Math.floor(minutes / 60);
  if (!h) return t("{m} min", { m: minutes });
  return t("{h} h {m} min", { h, m: minutes % 60 });
}

export function bytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = n / 1024;
  let i = 0;
  while (value >= 1000 && i < units.length - 1) {
    value /= 1024;
    i++;
  }
  return `${value < 10 ? value.toFixed(1) : Math.round(value)} ${units[i]}`;
}

const LOSSLESS = ["FLAC", "ALAC", "WAV", "AIFF", "PCM"];

/** 44100 as "44.1", 96000 as "96". */
export const kilo = (hz: number) => String(Number((hz / 1000).toFixed(1)));

export function isLossless(codec: string): boolean {
  return LOSSLESS.includes(codec.toUpperCase());
}

/** The short quality label in lists: "FLAC 24/96" or "MP3 320". */
export function quality(track: Track): string {
  if (!track.codec) return "";
  if (isLossless(track.codec)) {
    if (!track.sampleRate) return track.codec;
    return `${track.codec} ${track.bitDepth ? `${track.bitDepth}/` : ""}${kilo(track.sampleRate)}`;
  }
  return track.bitrateKbps ? `${track.codec} ${track.bitrateKbps}` : track.codec;
}

/** Everything known about the stream that is playing. */
export function streamFacts(info: StreamInfo): string[] {
  const channels = { 1: t("Mono"), 2: t("Stereo") }[info.channels] ?? t("{n} channels", { n: info.channels });
  return [
    info.codec,
    info.lossless ? t("Lossless") : t("Lossy"),
    `${kilo(info.sampleRate)} kHz`,
    info.bitDepth ? `${info.bitDepth} bit` : "",
    info.bitrateKbps ? `${info.bitrateKbps} kbps` : "",
    channels,
  ].filter(Boolean);
}

export function ago(ms: number, now = Date.now()): string {
  const minutes = Math.floor((now - ms) / 60_000);
  if (minutes < 1) return t("Just now");
  if (minutes < 60) return t("{n} min ago", { n: minutes });
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return t("{n} h ago", { n: hours });
  const days = Math.floor(hours / 24);
  if (days < 7) return days === 1 ? t("Yesterday") : t("{n} days ago", { n: days });
  return new Date(ms).toLocaleDateString();
}

// Only Windows and Android show an app's own addresses as a web server.
const ART = typeof navigator !== "undefined" && /iPhone|iPad|Macintosh/.test(navigator.userAgent) ? "art://localhost" : "http://art.localhost";

// Covers are only given to who knows this. YouTube's frame does not.
let artKey = "";
export const setArtKey = (key: string): void => void (artKey = key);

/** Address of a cover in one of the three cached sizes. */
export function coverUrl(art: string | null, size: "s" | "m" | "l"): string | null {
  if (!art) return null;
  if (art.startsWith("https://")) return `${ART}/remote?s=${size}&k=${artKey}&u=${encodeURIComponent(art)}`;
  return `${ART}/${art}?s=${size}&k=${artKey}`;
}
