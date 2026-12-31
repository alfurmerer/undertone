// "Floating Islands": the panels lie on the desktop, each where the listener
// puts it. The window itself is cut to their shapes, so everything between
// them belongs to the desktop. See system/islands.rs for that half.

import { type ReactNode, type MouseEvent, type PointerEvent, useEffect, useState } from "react";
import { cx } from "@/components/base";
import { EmbedSlot } from "@/components/Embed";
import { t } from "@/i18n";
import { api } from "@/services/api";
import { usePlayer } from "@/stores/player";
import { patchAppearance, useSettings } from "@/stores/settings";
import { useUi } from "@/stores/ui";
import { type Box, boxOf, fit, type IslandId, placeOf, type Screen } from "@/themes/islands";
import { PageView } from "./PageView";
import { PlayerBar } from "./PlayerBar";
import { QueuePanel } from "./QueuePanel";
import { Sidebar } from "./Sidebar";
import { TopBar } from "./TopBar";

export function Islands() {
  const sidebar = useSettings((s) => s.appearance.sidebar);
  const { queueOpen, nowPlaying } = useUi();
  const embedded = usePlayer((s) => s.embed !== null);
  const screen = useScreen();
  useShapes();
  useArrival();
  return (
    <div onMouseDown={keepWindow} className={nowPlaying ? "hidden" : "contents"}>
      {sidebar !== "hidden" && <Island id="side" screen={screen} width={sidebar === "icons" ? 64 : undefined}><Sidebar /></Island>}
      <Island id="main" screen={screen}>
        <div className="glass pane flex size-full flex-col overflow-hidden">
          <TopBar />
          <PageView />
        </div>
      </Island>
      {(queueOpen || embedded) && (
        <Island id="queue" screen={screen}>
          <div className="flex size-full flex-col gap-2.5">
            {embedded && <EmbedSlot className="aspect-video min-h-52 w-full shrink-0" />}
            <QueuePanel />
          </div>
        </Island>
      )}
      <Island id="player" screen={screen}><PlayerBar /></Island>
    </div>
  );
}

/** Places that move the window elsewhere move only their panel here. Tauri
 *  listens on the document, which then never hears of the press. */
export const keepWindow = (e: MouseEvent) => e.stopPropagation();

const CONTROLS = "button, a, input, textarea, select, label, [role=switch], [role=slider]";

function Island({ id, screen, width, children }: { id: IslandId; screen: Screen; width?: number; children: ReactNode }) {
  const place = useSettings((s) => s.appearance.islands.places[id]);
  const [held, setHeld] = useState<Box | null>(null);
  const box = held ?? boxOf(id, place, screen);

  const grab = (e: PointerEvent<HTMLElement>, how: "move" | "size") => {
    const target = e.target as Element;
    if (e.button !== 0 || (how === "move" && (target.closest(CONTROLS) || !(id === "player" || target.closest("[data-tauri-drag-region]"))))) return;
    const from = { x: e.clientX, y: e.clientY };
    const handle = e.currentTarget;
    let now: Box | null = null;
    const move = (e: globalThis.PointerEvent) => {
      const [dx, dy] = [e.clientX - from.x, e.clientY - from.y];
      // A few pixels of slack tell a click from a drag.
      if (!now && Math.hypot(dx, dy) < 4) return;
      if (!now) handle.setPointerCapture(e.pointerId);
      now = fit(id, how === "move" ? { ...box, x: box.x + dx, y: box.y + dy } : { ...box, w: Math.min(box.w + dx, screen.w - box.x), h: Math.min(box.h + dy, screen.h - box.y) }, screen);
      setHeld(now);
    };
    const drop = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", drop);
      window.removeEventListener("pointercancel", drop);
      if (now) patchAppearance({ islands: { places: { [id]: placeOf(now, screen) } } });
      setHeld(null);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", drop);
    window.addEventListener("pointercancel", drop);
  };

  return (
    <div
      data-island={id}
      onPointerDown={(e) => grab(e, "move")}
      style={{ left: box.x, top: box.y, width: width ?? box.w, height: id === "player" ? undefined : box.h }}
      className={cx("island group/island fixed", id === "player" ? "z-3" : id === "main" ? "z-1" : "z-2", held && "held")}
    >
      {children}
      {!width && (
        <span
          title={t("Drag to resize")}
          onPointerDown={(e) => {
            e.stopPropagation();
            grab(e, "size");
          }}
          className={cx("absolute z-30 opacity-0 transition-opacity group-hover/island:opacity-70", id === "player" ? "inset-y-6 right-0 w-2.5 cursor-ew-resize" : "right-0 bottom-0 size-5 cursor-nwse-resize")}
        >
          {id !== "player" && <span className="absolute right-2 bottom-2 size-2 rounded-br-md border-r-2 border-b-2 border-text/70" />}
        </span>
      )}
    </div>
  );
}

function useScreen(): Screen {
  const read = () => ({ w: window.innerWidth, h: window.innerHeight });
  const [screen, setScreen] = useState(read);
  useEffect(() => {
    const onResize = () => setScreen(read());
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);
  return screen;
}

/** Room around a panel for its shadow. Clicks there still reach the app. */
const HALO = { island: 20, popover: 26 };

/** Tells the backend which parts of the window are to be seen. */
function useShapes(): void {
  useEffect(() => {
    let [handle, last] = [0, ""];
    const measure = () => {
      handle = 0;
      const shapes: number[][] = [];
      // Something that wants the whole screen gets it.
      if (!document.querySelector("[data-cover]")) {
        for (const e of document.querySelectorAll<HTMLElement>("[data-island], .popover")) {
          // Not getBoundingClientRect: panels grow a little while they open.
          const box = e.getBoundingClientRect();
          const [w, h] = [e.offsetWidth, e.offsetHeight];
          if (!w || !h) continue;
          const halo = e.dataset.island ? HALO.island : HALO.popover;
          const [x, y] = [box.x + (box.width - w) / 2, box.y + (box.height - h) / 2];
          shapes.push([x - halo, y - halo, w + 2 * halo, h + 2 * halo, 24 + halo].map(Math.round));
        }
        if (!shapes.length) return;
      }
      const text = JSON.stringify(shapes);
      if (text === last) return;
      last = text;
      void api.shapeIslands(shapes).catch(() => (last = ""));
    };
    const soon = () => {
      if (!handle) handle = requestAnimationFrame(measure);
    };
    // Whatever opens, closes, moves or grows changes the document.
    const watcher = new MutationObserver(soon);
    watcher.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["style", "class", "data-cover"] });
    const events = ["resize", "animationend", "transitionend", "visibilitychange"];
    events.forEach((name) => document.addEventListener(name, soon));
    window.addEventListener("resize", soon);
    measure();
    return () => {
      watcher.disconnect();
      events.forEach((name) => document.removeEventListener(name, soon));
      window.removeEventListener("resize", soon);
      cancelAnimationFrame(handle);
    };
  }, []);
}

/** The panels drift in when the key brings them back. */
function useArrival(): void {
  useEffect(() => {
    const root = document.documentElement;
    let timer = 0;
    const arrive = () => {
      if (document.hidden) return;
      root.toggleAttribute("data-arriving", true);
      clearTimeout(timer);
      timer = window.setTimeout(() => root.removeAttribute("data-arriving"), 900);
    };
    arrive();
    document.addEventListener("visibilitychange", arrive);
    return () => {
      clearTimeout(timer);
      root.removeAttribute("data-arriving");
      document.removeEventListener("visibilitychange", arrive);
    };
  }, []);
}
