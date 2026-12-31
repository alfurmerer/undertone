// The look of the app as data: defaults, merging and presets. The backend
// stores this as is, so everything about it is decided here.

import type { SceneId } from "@/visualizers/scenes";
import type { IslandId, Place } from "./islands";

export type VisualizerStyle =
  | "bars" | "mirror" | "wave" | "ring" | "particles" | "aurora" | "ripple" | "nebula";

export const VISUALIZERS: { id: VisualizerStyle; name: string; shader: boolean }[] = [
  { id: "bars", name: "Bars", shader: false },
  { id: "mirror", name: "Mirror", shader: false },
  { id: "wave", name: "Wave", shader: false },
  { id: "ring", name: "Ring", shader: false },
  { id: "particles", name: "Particles", shader: false },
  { id: "aurora", name: "Aurora", shader: true },
  { id: "ripple", name: "Ripple", shader: true },
  { id: "nebula", name: "Nebula", shader: true },
];

/** Picture backgrounds, which move with or without music. */
export const SCENES: { id: SceneId; name: string }[] = [
  { id: "liquid", name: "Liquid chrome" },
  { id: "silk", name: "Black silk" },
  { id: "mercury", name: "Mercury" },
  { id: "cosmos", name: "Cosmos" },
  { id: "stars", name: "Stars" },
  { id: "snow", name: "Snow" },
  { id: "blackhole", name: "Black hole" },
  { id: "rainbow", name: "Rainbow" },
  { id: "rain", name: "Rain" },
  { id: "sunset", name: "Sunset" },
  { id: "ocean", name: "Ocean" },
  { id: "fireflies", name: "Fireflies" },
  { id: "synthwave", name: "Synthwave" },
  { id: "bokeh", name: "City lights" },
];

export type PageId =
  | "home" | "search" | "recommended" | "discover" | "library" | "downloads" | "playlists" | "favorites" | "recent"
  | "equalizer" | "visualizer" | "statistics" | "settings";

export const PAGES: PageId[] = [
  "home", "search", "recommended", "discover", "library", "downloads", "playlists", "favorites", "recent",
  "equalizer", "visualizer", "statistics", "settings",
];

export type HomeSection =
  | "quick" | "today" | "continue" | "recommended" | "added" | "rediscover" | "artists" | "mostPlayed" | "genres"
  | "playlists" | "favorites" | "stats";
export const HOME_SECTIONS: HomeSection[] = [
  "quick", "today", "continue", "recommended", "added", "rediscover", "artists", "mostPlayed", "genres", "playlists",
  "favorites", "stats",
];

/** "islands" puts every panel on the desktop by itself, on computers only. */
export type Interface = "glass" | "classic" | "islands";

export type WelcomeFont = "app" | "fraunces" | "instrument" | "grotesk" | "unbounded" | "caveat" | "mono" | "own";

export interface Welcome {
  /** What to call the listener. Empty for no name. */
  name: string;
  font: WelcomeFont;
  /** A font installed on this device, for `font: "own"`. */
  ownFont: string;
  size: "small" | "medium" | "large";
  /** Uses the font for every heading on Home. */
  everywhere: boolean;
  /** Another greeting each time, or always the plain one for the hour. */
  varied: boolean;
  /** Now and then something unexpected. */
  surprises: boolean;
  /** The listener's own greetings; `{name}` stands for their name. */
  own: string[];
  date: boolean;
}

export interface Appearance {
  /** What panels and controls are made of. */
  interface: Interface;
  islands: {
    /** Shows and hides the panels, in every program. Empty for none. */
    key: string;
    /** Whether the listener was asked for that key. */
    asked: boolean;
    onTop: boolean;
    places: Record<IslandId, Place>;
  };
  theme: "dark" | "light" | "system";
  accentSource: "artwork" | "custom" | "rainbow";
  accent: string;
  background: "plain" | "gradient" | "artwork" | "reactive" | "scene";
  backgroundColor: string;
  gradient: [string, string];
  backgroundVisualizer: VisualizerStyle;
  backgroundScene: SceneId;
  transparency: boolean;
  /** How solid panels are, 0 to 100. */
  panelOpacity: number;
  windowMaterial: "none" | "mica" | "acrylic";
  density: "compact" | "cozy" | "spacious";
  corners: "sharp" | "soft" | "round";
  layout: "compact" | "expanded";
  playerBar: "floating" | "docked";
  sidebar: "full" | "icons" | "hidden";
  sidebarOrder: PageId[];
  sidebarHidden: PageId[];
  sidebarPlaylists: boolean;
  homeOrder: HomeSection[];
  homeHidden: HomeSection[];
  welcome: Welcome;
  motion: "full" | "subtle" | "off";
  effects: {
    artworkGlow: boolean;
    pageTransitions: boolean;
    hoverLift: boolean;
    backgroundMotion: boolean;
    barVisualizer: boolean;
  };
  visualizerFps: number;
  /** Strength of audio reactions, 0 to 200. */
  sensitivity: number;
  nowPlaying: {
    layout: "side" | "center";
    visualizer: VisualizerStyle | "none";
    background: "artwork" | "reactive" | "scene" | "plain";
    cover: "square" | "disc";
    quality: boolean;
    lyrics: boolean;
  };
  mini: {
    style: "bar" | "card" | "disc" | "strip";
    visualizer: VisualizerStyle | "none";
    /** Blur the desktop behind it. */
    glass: boolean;
    onTop: boolean;
    /** How solid the glass is, 0 to 100. */
    tint: number;
  };
}

/** The settings each interface keeps for itself, so that switching between
 *  them brings back what the listener had chosen there. */
type Own = Pick<
  Appearance,
  "theme" | "accentSource" | "accent" | "background" | "backgroundColor" | "gradient" | "backgroundVisualizer"
  | "backgroundScene" | "transparency" | "panelOpacity" | "corners"
> & { nowPlaying: Pick<Appearance["nowPlaying"], "background"> };

export const INTERFACES: Record<Interface, Own> = {
  glass: {
    theme: "dark",
    accentSource: "custom",
    accent: "#f1f4f6",
    background: "scene",
    backgroundColor: "#060708",
    gradient: ["#2b2e34", "#17181c"],
    backgroundVisualizer: "aurora",
    backgroundScene: "liquid",
    transparency: true,
    panelOpacity: 42,
    corners: "soft",
    nowPlaying: { background: "scene" },
  },
  islands: {
    theme: "dark",
    accentSource: "custom",
    accent: "#f1f4f6",
    // The desktop is the background; Now Playing still has one of its own.
    background: "plain",
    backgroundColor: "#060708",
    gradient: ["#2b2e34", "#17181c"],
    backgroundVisualizer: "aurora",
    backgroundScene: "liquid",
    transparency: true,
    panelOpacity: 84,
    corners: "soft",
    nowPlaying: { background: "scene" },
  },
  classic: {
    theme: "dark",
    accentSource: "artwork",
    accent: "#74d8c4",
    background: "artwork",
    backgroundColor: "#0b1013",
    gradient: ["#12343b", "#3a2430"],
    backgroundVisualizer: "aurora",
    backgroundScene: "cosmos",
    transparency: true,
    panelOpacity: 55,
    corners: "soft",
    nowPlaying: { background: "artwork" },
  },
};

export const DEFAULTS: Appearance = {
  interface: "glass",
  islands: { key: "", asked: false, onTop: true, places: { side: [], main: [], queue: [], player: [] } },
  ...INTERFACES.glass,
  windowMaterial: "none",
  density: "cozy",
  layout: "expanded",
  playerBar: "floating",
  sidebar: "full",
  sidebarOrder: PAGES,
  sidebarHidden: [],
  sidebarPlaylists: true,
  homeOrder: HOME_SECTIONS,
  homeHidden: [],
  welcome: { name: "", font: "app", ownFont: "", size: "medium", everywhere: false, varied: true, surprises: true, own: [], date: true },
  motion: "full",
  effects: {
    artworkGlow: true,
    pageTransitions: true,
    hoverLift: true,
    backgroundMotion: true,
    barVisualizer: false,
  },
  visualizerFps: 60,
  sensitivity: 100,
  nowPlaying: {
    layout: "side",
    visualizer: "mirror",
    background: INTERFACES.glass.nowPlaying.background,
    cover: "square",
    quality: true,
    lyrics: true,
  },
  mini: { style: "bar", visualizer: "wave", glass: true, onTop: true, tint: 45 },
};

function isObject(v: unknown): v is Record<string, unknown> {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

/** Overlays saved values on the defaults, ignoring any of the wrong type. */
function overlay<T>(base: T, saved: unknown): T {
  if (!isObject(base) || !isObject(saved)) return base;
  const out: Record<string, unknown> = { ...base };
  for (const [key, value] of Object.entries(base)) {
    const given = saved[key];
    if (given === undefined) continue;
    if (isObject(value)) out[key] = overlay(value, given);
    else if (typeof given === typeof value && Array.isArray(given) === Array.isArray(value)) out[key] = given;
  }
  return out as T;
}

/** Keeps the saved order, drops unknown entries, and puts each new one after
 *  the entry it follows by default. */
export function reconcile<T extends string>(saved: T[], all: readonly T[]): T[] {
  const order = saved.filter((id, i) => all.includes(id) && saved.indexOf(id) === i);
  all.forEach((id, i) => {
    if (!order.includes(id)) order.splice(i ? order.indexOf(all[i - 1]!) + 1 : 0, 0, id);
  });
  return order;
}

export function resolveAppearance(saved: Record<string, unknown>): Appearance {
  const a = overlay(DEFAULTS, saved);
  return {
    ...a,
    sidebarOrder: reconcile(a.sidebarOrder, PAGES),
    homeOrder: reconcile(a.homeOrder, HOME_SECTIONS),
    // Settings must stay reachable, or this could not be undone.
    sidebarHidden: a.sidebarHidden.filter((id) => id !== "settings"),
  };
}

type Saved = Record<string, unknown>;

/** What `a` has chosen of the things each interface keeps for itself. */
function ownOf(a: Appearance): Own {
  const own = Object.fromEntries(Object.keys(INTERFACES.classic).map((key) => [key, a[key as keyof Own]]));
  return { ...(own as unknown as Own), nowPlaying: { background: a.nowPlaying.background } };
}

/** The changes that switch to another interface, given what is saved. */
export function switchTo(to: Interface, saved: Saved): Saved {
  const now = resolveAppearance(saved);
  if (now.interface === to) return {};
  const kept = isObject(saved.kept) ? saved.kept[to] : undefined;
  return { ...overlay(INTERFACES[to], kept), interface: to, kept: { [now.interface]: ownOf(now) } };
}

/** What to save the first time this version starts. Settings from before
 *  there was a choice belong to the classic interface and stay with it. */
export function adopt(saved: Saved): Saved {
  if (saved.interface) return {};
  if (!Object.keys(saved).length) return { interface: DEFAULTS.interface };
  const before = overlay({ ...DEFAULTS, ...INTERFACES.classic, nowPlaying: { ...DEFAULTS.nowPlaying, ...INTERFACES.classic.nowPlaying } }, saved);
  return { ...INTERFACES.glass, interface: "glass", kept: { classic: ownOf(before) } };
}

/** The base colour of the "All black" background, which makes panels black too. */
export const BLACK = "#000000";

type Look = Partial<Omit<Appearance, "effects" | "nowPlaying" | "mini" | "interface" | "islands" | "welcome">> & {
  effects?: Partial<Appearance["effects"]>;
  nowPlaying?: Partial<Appearance["nowPlaying"]>;
  mini?: Partial<Appearance["mini"]>;
};

/** Ready-made looks. Each one is applied on top of the current settings. */
export const BUILT_IN: { name: string; swatch: [string, string, string]; look: Look }[] = [
  {
    name: "Liquid Chrome",
    swatch: ["#060708", "#6d7278", "#f1f4f6"],
    look: INTERFACES.glass,
  },
  {
    name: "Black Silk",
    swatch: ["#08080a", "#3c3e43", "#dfe3e8"],
    look: { ...INTERFACES.glass, accent: "#dfe3e8", backgroundScene: "silk", panelOpacity: 36 },
  },
  {
    name: "Tidepool",
    swatch: ["#0b1013", "#12343b", "#74d8c4"],
    look: { theme: "dark", accentSource: "artwork", background: "artwork", backgroundColor: "#0b1013", transparency: true, panelOpacity: 55, corners: "soft", motion: "full" },
  },
  {
    name: "Ember",
    swatch: ["#140e0c", "#4a2418", "#ff9d66"],
    look: { theme: "dark", accentSource: "custom", accent: "#ff9d66", background: "gradient", backgroundColor: "#140e0c", gradient: ["#4a2418", "#2b1a2c"], transparency: true, panelOpacity: 60 },
  },
  {
    name: "Northern",
    swatch: ["#0a1016", "#173a4a", "#8fd0ff"],
    look: { theme: "dark", accentSource: "artwork", background: "reactive", backgroundVisualizer: "aurora", backgroundColor: "#0a1016", transparency: true, panelOpacity: 40, effects: { barVisualizer: true }, nowPlaying: { background: "reactive" } },
  },
  {
    name: "Deep Space",
    swatch: ["#07060f", "#4b2a86", "#b9a2ff"],
    look: { theme: "dark", accentSource: "custom", accent: "#b9a2ff", background: "scene", backgroundScene: "cosmos", backgroundColor: "#07060f", transparency: true, panelOpacity: 45, nowPlaying: { background: "scene" } },
  },
  {
    name: "Event Horizon",
    swatch: ["#050508", "#7a3b12", "#ffb067"],
    look: { theme: "dark", accentSource: "custom", accent: "#ffb067", background: "scene", backgroundScene: "blackhole", backgroundColor: "#050508", transparency: true, panelOpacity: 45, nowPlaying: { background: "scene" } },
  },
  {
    name: "Snowfall",
    swatch: ["#0a1220", "#33496b", "#bcd8ff"],
    look: { theme: "dark", accentSource: "custom", accent: "#bcd8ff", background: "scene", backgroundScene: "snow", backgroundColor: "#0a1220", transparency: true, panelOpacity: 50, nowPlaying: { background: "scene" } },
  },
  {
    name: "Neon Drive",
    swatch: ["#0d0518", "#8a1c7c", "#ff7ad1"],
    look: { theme: "dark", accentSource: "custom", accent: "#ff7ad1", background: "scene", backgroundScene: "synthwave", backgroundColor: "#0d0518", transparency: true, panelOpacity: 50, nowPlaying: { background: "scene" } },
  },
  {
    name: "Prism",
    swatch: ["#0c0c10", "#3a2a5c", "linear-gradient(90deg, #ff8a80, #ffd56b, #8be28b, #7ccfff, #c7a0ff)"],
    look: { theme: "dark", accentSource: "rainbow", background: "scene", backgroundScene: "rainbow", backgroundColor: "#0c0c10", transparency: true, panelOpacity: 62, nowPlaying: { background: "scene" } },
  },
  {
    name: "Midnight",
    swatch: [BLACK, BLACK, "#e9ecec"],
    look: { theme: "dark", accentSource: "artwork", accent: "#e9ecec", background: "plain", backgroundColor: BLACK, transparency: false, nowPlaying: { background: "plain" } },
  },
  {
    name: "Paper",
    swatch: ["#f3f1ea", "#d9e4dc", "#1f6f5c"],
    look: { theme: "light", accentSource: "custom", accent: "#1f6f5c", background: "gradient", backgroundColor: "#f3f1ea", gradient: ["#d9e4dc", "#efe3d3"], transparency: true, panelOpacity: 70 },
  },
  {
    name: "Plain",
    swatch: ["#101416", "#101416", "#c9d3d5"],
    look: { theme: "dark", accentSource: "custom", accent: "#c9d3d5", background: "plain", backgroundColor: "#101416", transparency: false, corners: "sharp", motion: "off", density: "compact", effects: { artworkGlow: false, pageTransitions: false, hoverLift: false, backgroundMotion: false, barVisualizer: false }, nowPlaying: { visualizer: "none", background: "plain" }, mini: { visualizer: "none" } },
  },
];
