// A source's own player, for sources that allow no other.
//
// YouTube asks that its player is seen whole while it plays, that nothing lies
// on top of it, and that its ads are left alone. So it gets a place in every
// layout, rests while something covers it, and nothing inside it is touched.
//
// A frame loses everything when it moves in the document. That is why there is
// one, above the layout, that follows whichever slot is shown.

import { useEffect, useRef, useState } from "react";
import { create } from "zustand";
import { t } from "@/i18n";
import { api } from "@/services/api";
import { mayFrame } from "@/services/phone";
import type { Embed, EmbedReport } from "@/services/types";
import { readNews, YouTubeLine, youTubeAddress, youTubeProblem } from "@/services/youtube";
import { positionOf, usePlayer } from "@/stores/player";
import { cx } from "./base";

interface Slot {
  element: HTMLElement;
  level: number;
}

const useSlots = create<{ slots: Slot[] }>(() => ({ slots: [] }));

/** Keeps a place free for the player. The latest one gets it. `level` is
 * where it has to lie to be in front of the page around the slot. */
export function EmbedSlot({ className, level = 21 }: { className?: string; level?: number }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const slot = { element: ref.current!, level };
    useSlots.setState((s) => ({ slots: [...s.slots, slot] }));
    return () => useSlots.setState((s) => ({ slots: s.slots.filter((x) => x !== slot) }));
  }, [level]);
  return <div ref={ref} className={cx("rounded-lg bg-black", className)} />;
}

export function EmbedLayer() {
  const embed = usePlayer((s) => s.embed);
  useStage();
  if (embed?.provider !== "youtube") return null;
  return mayFrame() ? <YouTubePlayer key={embed.id} embed={embed} /> : <NoPlayer key={embed.id} id={embed.id} />;
}

/** On a phone where a website in a frame could pose as the app. */
function NoPlayer({ id }: { id: number }) {
  useEffect(() => {
    void api.embedReport(id, { type: "failed", message: t("This phone's Android System WebView is too old to show YouTube safely. Update it in the Play Store.") });
  }, [id]);
  return null;
}

/** Tells the player whether this window can be seen. */
function useStage() {
  useEffect(() => {
    const tell = () => void api.embedStage(!document.hidden);
    tell();
    document.addEventListener("visibilitychange", tell);
    return () => document.removeEventListener("visibilitychange", tell);
  }, []);
}

/** Whether every part of the frame is on screen with nothing in front. */
function isClear(frame: HTMLElement): boolean {
  if (document.hidden) return false;
  const box = frame.getBoundingClientRect();
  if (box.width < 200 || box.height < 200) return false;
  return [0.03, 0.5, 0.97].every((x) =>
    [0.03, 0.5, 0.97].every((y) => document.elementFromPoint(box.left + box.width * x, box.top + box.height * y) === frame));
}

/** Without a word from YouTube for this long, it is not coming. */
const PATIENCE = 20_000;

function YouTubePlayer({ embed }: { embed: Embed }) {
  const frame = useRef<HTMLIFrameElement>(null);
  const slot = useSlots((s) => s.slots.at(-1));
  const [address] = useState(() => youTubeAddress(embed.providerRef, positionOf(usePlayer.getState())));

  // Follow the slot, also while the layout moves.
  useEffect(() => {
    const element = frame.current!;
    if (!slot) {
      element.style.visibility = "hidden";
      return;
    }
    element.style.zIndex = String(slot.level);
    let last = "";
    let timer = 0;
    const follow = () => {
      const { left, top, width, height } = slot.element.getBoundingClientRect();
      const now = `${left},${top},${width},${height}`;
      if (now !== last) {
        last = now;
        Object.assign(element.style, { visibility: "visible", left: `${left}px`, top: `${top}px`, width: `${width}px`, height: `${height}px` });
      }
    };
    const watch = () => {
      const before = last;
      follow();
      // Every frame while it moves, now and then while it does not.
      timer = window.setTimeout(watch, last === before ? 120 : 16);
    };
    watch();
    window.addEventListener("resize", follow);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("resize", follow);
    };
  }, [slot]);

  // Everything between the app and the player.
  useEffect(() => {
    const line = new YouTubeLine(frame.current!);
    const report = (r: EmbedReport) => void api.embedReport(embed.id, r);
    const born = Date.now();
    let heard = false;
    let over = false;
    let state: ReturnType<typeof readNews> = {};
    let [secs, durationSecs] = [positionOf(usePlayer.getState()), null as number | null];
    /** What it was last told to do. */
    let told: boolean | null = null;
    let reported = { state: "", at: 0 };
    let doubt = 0;
    /** Its own buttons changed what the app wants; the app has yet to hear. */
    let news: { playing: boolean; until: number } | null = null;
    let seeks = embed.seeks;
    let sound = "";
    let speed = 1;

    const end = (r: EmbedReport) => {
      if (over) return;
      over = true;
      report(r);
    };

    /** Makes the player do what the app wants. */
    const steer = () => {
      const s = usePlayer.getState();
      if (!heard || over || s.embed?.id !== embed.id) return;
      const loudness = `${s.muted} ${s.volume}`;
      if (loudness !== sound) {
        sound = loudness;
        line.tell("setVolume", Math.round(s.volume * 100));
        line.tell(s.muted ? "mute" : "unMute");
      }
      if (s.speed !== speed) line.tell("setPlaybackRate", (speed = s.speed));
      if (s.embed.seeks !== seeks) {
        seeks = s.embed.seeks;
        secs = s.positionSecs;
        line.tell("seekTo", secs, true);
      }
      if (news && s.embed.playing !== news.playing && Date.now() < news.until) return;
      news = null;
      const play = s.embed.playing && isClear(frame.current!);
      if (play !== told) {
        told = play;
        if (play || state?.state === "playing" || state?.state === "loading") line.tell(play ? "playVideo" : "pauseVideo");
      }
    };

    /** Tells the app that the player's own buttons were used. */
    const agree = (playing: boolean) => {
      told = playing;
      news = { playing, until: Date.now() + 2000 };
      report({ type: "now", state: playing ? "playing" : "paused", secs, durationSecs, byHand: true });
    };

    const hear = (e: MessageEvent) => {
      if (over || !line.sent(e)) return;
      const said = readNews(e.data);
      if (!said) return;
      heard = true;
      if (said.error !== undefined) return end({ type: "failed", message: youTubeProblem(said.error) });
      if (said.secs !== undefined) secs = said.secs;
      if (said.durationSecs !== undefined) durationSecs = said.durationSecs;
      if (said.state) state = said;
      if (state?.state === "ended") return end({ type: "finished" });
      const doing = state?.state === "waiting" || !state?.state ? (told ? "loading" : "paused") : state.state as "playing" | "paused" | "loading";
      const changed = doing !== reported.state;
      if (changed || (doing === "playing" && Date.now() - reported.at > 1000)) {
        // Its own buttons were used if it does what nobody told it to.
        const started = changed && doing === "playing" && told === false;
        const stopped = changed && doing === "paused" && told === true && reported.state === "playing";
        reported = { state: doing, at: Date.now() };
        if (started) agree(true);
        else report({ type: "now", state: doing, secs, durationSecs, byHand: false });
        // A phone stops it a moment before it says that the app is hidden.
        clearTimeout(doubt);
        if (stopped) doubt = window.setTimeout(() => told && reported.state === "paused" && !document.hidden && agree(false), 400);
      }
      steer();
    };

    window.addEventListener("message", hear);
    const stop = usePlayer.subscribe(steer);
    const timer = setInterval(() => {
      if (!heard) {
        line.greet();
        if (Date.now() - born > PATIENCE && !document.hidden) end({ type: "failed", message: t("YouTube did not answer. Check the internet connection.") });
      }
      steer();
    }, 250);
    return () => {
      window.removeEventListener("message", hear);
      stop();
      clearTimeout(doubt);
      clearInterval(timer);
    };
  }, [embed.id]);

  return (
    <iframe
      ref={frame}
      title={t("YouTube player")}
      src={address}
      allow="autoplay; encrypted-media; fullscreen; picture-in-picture"
      referrerPolicy="strict-origin-when-cross-origin"
      className="fixed border-0 bg-black"
      style={{ visibility: "hidden" }}
    />
  );
}
