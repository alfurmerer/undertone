import { useEffect } from "react";
import { isTyping } from "@/layouts/TopBar";
import { toggleFavorite } from "@/services/actions";
import { api } from "@/services/api";
import { back, forward, go } from "@/stores/nav";
import { act, usePlayer } from "@/stores/player";
import { openDialog, useUi } from "@/stores/ui";

const NEXT_REPEAT = { off: "all", all: "one", one: "off" } as const;

/** Keys that work anywhere in the main window. */
export function useShortcuts(): void {
  useEffect(() => {
    const onKey = async (e: KeyboardEvent) => {
      const { dialog, menu, nowPlaying } = useUi.getState();
      if (dialog || menu || e.defaultPrevented) return;
      const run = (action: () => void) => {
        e.preventDefault();
        action();
      };
      const p = usePlayer.getState();

      if (e.key === "F11") return run(async () => (await import("@/pages/NowPlaying")).toggleFullscreen());
      if (e.key === "Escape" && nowPlaying) return run(async () => (await import("@/pages/NowPlaying")).closeNowPlaying());
      if (e.altKey && e.key === "ArrowLeft") return run(back);
      if (e.altKey && e.key === "ArrowRight") return run(forward);
      if (e.ctrlKey && !e.altKey) {
        switch (e.key) {
          case "ArrowRight": return run(() => act(api.next()));
          case "ArrowLeft": return run(() => act(api.previous()));
          case "ArrowUp": return run(() => act(api.changeVolume(0.05)));
          case "ArrowDown": return run(() => act(api.changeVolume(-0.05)));
          case "m": return run(() => act(api.toggleMiniPlayer()));
          case ",": return run(() => go({ page: "settings" }));
        }
        return;
      }
      if (isTyping(e.target) || e.altKey || e.metaKey) return;
      const onControl = (e.target as HTMLElement).closest?.("button, input, [role=switch]");
      switch (e.key) {
        // On a focused button, Space already means "press it".
        case " ": return onControl ? undefined : run(() => act(api.toggle()));
        case "ArrowRight": return onControl ? undefined : run(() => act(api.seekBy(10)));
        case "ArrowLeft": return onControl ? undefined : run(() => act(api.seekBy(-10)));
        case "?": return run(() => openDialog({ type: "shortcuts" }));
      }
      switch (e.key.toLowerCase()) {
        case "m": return run(() => act(api.setMuted(!p.muted)));
        case "s": return run(() => act(api.setShuffle(!p.shuffle)));
        case "r": return run(() => act(api.setRepeat(NEXT_REPEAT[p.repeat])));
        case "l": return p.track ? run(() => toggleFavorite(p.track!)) : undefined;
        case "q": return run(() => useUi.setState((s) => ({ queueOpen: !s.queueOpen })));
        case "n": return run(() => useUi.setState((s) => ({ nowPlaying: !s.nowPlaying })));
      }
    };
    // The side buttons of a mouse go back and forward, as in a browser.
    const onMouse = (e: MouseEvent) => {
      if (e.button === 3) back();
      if (e.button === 4) forward();
    };
    // The browser's own menu has nothing useful outside text fields.
    const onContext = (e: MouseEvent) => {
      if (!isTyping(e.target) && !window.getSelection()?.toString()) e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("mouseup", onMouse);
    window.addEventListener("contextmenu", onContext);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("mouseup", onMouse);
      window.removeEventListener("contextmenu", onContext);
    };
  }, []);
}
