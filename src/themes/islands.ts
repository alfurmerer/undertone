// Where the panels of "Floating Islands" lie on the desktop.

export type IslandId = "side" | "main" | "queue" | "player";

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Screen {
  w: number;
  h: number;
}

/** Saved as shares of the screen, so that it fits on another one as well.
 *  Empty while the panel is where it belongs by itself. */
export type Place = number[];

export const EDGE = 28;
const GAP = 22;
/** What each panel needs to stay usable. */
export const LEAST: Record<IslandId, Screen> = {
  side: { w: 200, h: 220 },
  main: { w: 460, h: 320 },
  queue: { w: 240, h: 220 },
  player: { w: 340, h: 64 },
};

const PLAYER = 88;

/** The arrangement to start with: loosely around the middle of the screen,
 *  with some of the desktop showing on every side. */
export function usual(id: IslandId, s: Screen): Box {
  const side = 224;
  const queue = Math.min(330, s.w * 0.24);
  const h = Math.max(LEAST.main.h, Math.min(s.h - 2 * EDGE - GAP - PLAYER, s.h * 0.76));
  const top = Math.max(EDGE, (s.h - h - GAP - PLAYER) / 2);
  // The main panel in the middle of the screen, if that leaves it wide enough.
  const even = s.w - 2 * (EDGE + queue + GAP);
  const w = Math.max(LEAST.main.w, Math.min(1080, even >= 720 ? even : s.w - 2 * (EDGE + GAP) - side - queue));
  const middle = even >= 720 ? (s.w - w) / 2 : Math.max(EDGE + side + GAP, (s.w + side - queue - w) / 2);
  const wide = Math.min(960, s.w - 2 * EDGE);
  switch (id) {
    case "side": return { x: middle - GAP - side, y: top + h * 0.06, w: side, h: h * 0.88 };
    case "main": return { x: middle, y: top, w, h };
    case "queue": return { x: middle + w + GAP, y: top + h * 0.12, w: queue, h: h * 0.76 };
    case "player": return { x: (s.w - wide) / 2, y: top + h + GAP, w: wide, h: PLAYER };
  }
}

/** Keeps a panel large enough to use and entirely on the screen. */
export function fit(id: IslandId, box: Box, s: Screen): Box {
  const w = Math.min(Math.max(box.w, LEAST[id].w), s.w);
  const h = Math.min(Math.max(box.h, LEAST[id].h), s.h);
  return { x: Math.min(Math.max(box.x, 0), s.w - w), y: Math.min(Math.max(box.y, 0), s.h - h), w, h };
}

export function boxOf(id: IslandId, place: Place, s: Screen): Box {
  const own = place.length === 4 && place.every(Number.isFinite);
  const [x, y, w, h] = place as [number, number, number, number];
  return fit(id, own ? { x: x * s.w, y: y * s.h, w: w * s.w, h: h * s.h } : usual(id, s), s);
}

export function placeOf(box: Box, s: Screen): Place {
  return [box.x / s.w, box.y / s.h, box.w / s.w, box.h / s.h].map((v) => Math.round(v * 1e5) / 1e5);
}

/** The key that was pressed, as the backend wants it: "Control+Alt+KeyU".
 *  Null while only keys like Ctrl are down. */
export function keyFrom(e: Pick<KeyboardEvent, "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">): string | null {
  if (!e.code || /^(Control|Alt|Shift|Meta|OS)/.test(e.code)) return null;
  return [e.ctrlKey && "Control", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super", e.code].filter(Boolean).join("+");
}

const NAMES: Record<string, string> = {
  Control: "Ctrl", Super: "Win", Backquote: "`", Minus: "-", Equal: "=", Comma: ",", Period: ".", Slash: "/", Backslash: "\\",
  BracketLeft: "[", BracketRight: "]", Semicolon: ";", Quote: "'", ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→",
};

/** The same key for reading: "Ctrl + Alt + U". */
export function keyName(key: string): string {
  return key.split("+").map((part) => NAMES[part] ?? part.replace(/^(Key|Digit)/, "").replace(/^Numpad/, "Num ")).join(" + ");
}
