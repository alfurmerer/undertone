// Talks to YouTube's embedded player by the messages its own script sends.
// That script is not loaded: it would run with the app's own rights.
// https://developers.google.com/youtube/iframe_api_reference

import { t } from "@/i18n";
import type { Snapshot } from "./types";

/** Keeps no cookies until something is played. */
const ORIGIN = "https://www.youtube-nocookie.com";

export interface YouTubeNews {
  state?: Snapshot["state"] | "ended" | "waiting";
  secs?: number;
  durationSecs?: number;
  /** One of YouTube's error numbers. */
  error?: number;
}

export function youTubeAddress(id: string, startSecs: number): string {
  const options = new URLSearchParams({
    enablejsapi: "1",
    // Both say which app is asking, which YouTube requires.
    origin: location.origin,
    widget_referrer: "https://app.undertone.player",
    playsinline: "1",
    rel: "0",
    start: String(Math.floor(startSecs)),
  });
  return `${ORIGIN}/embed/${encodeURIComponent(id)}?${options}`;
}

const STATES: Record<number, YouTubeNews["state"]> = {
  [-1]: "waiting", 0: "ended", 1: "playing", 2: "paused", 3: "loading", 5: "waiting",
};

/** Reads one message of the player; `null` if it says nothing of interest. */
export function readNews(data: unknown): YouTubeNews | null {
  let message: { event?: string; info?: unknown };
  try {
    message = typeof data === "string" ? JSON.parse(data) : null;
  } catch {
    return null;
  }
  if (!message || typeof message !== "object") return null;
  const { event, info } = message;
  if (event === "onError") return { error: Number(info) };
  if ((event !== "infoDelivery" && event !== "initialDelivery") || !info || typeof info !== "object") return null;
  const { playerState, currentTime, duration } = info as Record<string, unknown>;
  const news: YouTubeNews = {};
  if (typeof playerState === "number") news.state = STATES[playerState];
  if (typeof currentTime === "number") news.secs = currentTime;
  if (typeof duration === "number" && duration > 0) news.durationSecs = duration;
  return news;
}

export const youTubeProblem = (code: number): string =>
  code === 101 || code === 150 ? t("It was removed, or its owner only lets it play on YouTube.")
  : code === 100 ? t("The video was removed or is private.")
  : t("YouTube could not play it here.");

/** The line to one player. */
export class YouTubeLine {
  constructor(private frame: HTMLIFrameElement) {}

  private send(message: object): void {
    this.frame.contentWindow?.postMessage(JSON.stringify({ id: 1, channel: "widget", ...message }), ORIGIN);
  }

  /** Repeated until it answers, as it may not be listening yet. */
  greet(): void {
    this.send({ event: "listening" });
    this.tell("addEventListener", "onError");
  }

  tell(func: string, ...args: unknown[]): void {
    this.send({ event: "command", func, args });
  }

  /** Whether a message came from this player and nobody else. */
  sent(e: MessageEvent): boolean {
    return e.origin === ORIGIN && e.source === this.frame.contentWindow;
  }
}
