// Turns the appearance settings into CSS variables.

import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Palette } from "@/services/types";
import { type Appearance, BLACK } from "./appearance";
import { hue, inkOn, mix, parse, readable, spectrum } from "./color";

const systemLight = window.matchMedia("(prefers-color-scheme: light)");

export function isLight(a: Appearance): boolean {
  return a.theme === "light" || (a.theme === "system" && systemLight.matches);
}

export function onSystemThemeChange(run: () => void): void {
  systemLight.addEventListener("change", run);
}

/** The page colour: the user's own, unless it fights the chosen theme. */
export function baseColor(a: Appearance): string {
  const [r, g, b] = parse(a.backgroundColor);
  const bright = r * 0.3 + g * 0.6 + b * 0.1 > 140;
  if (isLight(a)) return bright ? a.backgroundColor : "#eef2f1";
  return bright ? "#0b1013" : a.backgroundColor;
}

export function accentColor(a: Appearance, palette: Palette | null): string {
  if (a.accentSource === "rainbow") return hue(turn);
  return a.accentSource === "artwork" && palette ? palette.accent : a.accent;
}

/** Where on the colour wheel the rainbow accent is now. */
let turn = 0;
let turning: number | undefined;

/** Walks the accent around the colour wheel in two minutes, a small step at a
 *  time: each one makes the browser look at the whole page again. */
function turnRainbow(on: boolean, base: string): void {
  clearInterval(turning);
  turning = undefined;
  if (!on) return;
  turning = window.setInterval(() => {
    if (document.hidden) return;
    turn = (turn + 3) % 360;
    document.documentElement.style.setProperty("--accent", readable(hue(turn), base, 4.5));
  }, 1000);
}

let windowTheme: Appearance["theme"] | undefined;

/** Tells Windows too, which tints window glass and shadows to match. */
function themeWindow(theme: Appearance["theme"]): void {
  if (theme === windowTheme) return;
  windowTheme = theme;
  // Phones have no window to tint.
  getCurrentWindow().setTheme(theme === "system" ? null : theme).catch(() => undefined);
}

export function applyTheme(a: Appearance, palette: Palette | null): void {
  themeWindow(a.theme);
  const root = document.documentElement;
  const light = isLight(a);
  const base = baseColor(a);
  const accent = readable(accentColor(a, palette), base, 4.5);
  // On pure black, panels stay black as well, with only a trace of grey.
  const panel = base === BLACK ? "#0b0c0d" : mix(base, light ? "#ffffff" : a.interface !== "classic" ? "#2a2d33" : "#24343a", light ? 0.6 : 0.28);
  const [r, g, b] = parse(panel);
  const rainbow = a.accentSource === "rainbow";
  // Scenes have bright and sharp spots, so panels in front hide more of them.
  // Glass blurs and dims what is behind it instead.
  const glass = a.interface !== "classic";
  const chosen = a.background === "scene" && !glass ? a.panelOpacity * 0.65 + 35 : a.panelOpacity;
  const opacity = a.transparency ? chosen / 100 : 1;

  const set = (name: string, value: string) => root.style.setProperty(name, value);
  set("--base", base);
  set("--accent", accent);
  // Rainbow surfaces show every hue at once, all of them light.
  set("--ink", rainbow ? "#0b1013" : inkOn(accent));
  set("--panel", `rgb(${r} ${g} ${b} / ${opacity})`);

  if (rainbow) {
    const all = spectrum(200);
    set("--rainbow", `linear-gradient(100deg, ${all.join(", ")})`);
    set("--rainbow-up", `linear-gradient(to top, ${all.join(", ")})`);
    all.slice(0, 7).forEach((c, i) => set(`--hue-${i}`, readable(c, base, 3.5)));
  }
  root.toggleAttribute("data-rainbow", rainbow);
  turnRainbow(rainbow && a.motion !== "off", base);

  // The islands are made of the same glass.
  root.dataset.interface = glass ? "glass" : "classic";
  root.toggleAttribute("data-islands", a.interface === "islands");
  root.dataset.theme = light ? "light" : "dark";
  root.dataset.density = a.density;
  root.dataset.corners = a.corners;
  root.dataset.motion = a.motion;
  root.toggleAttribute("data-transparent", a.transparency);
  const soft = ["aurora", "ripple", "nebula"].includes(a.backgroundVisualizer);
  root.toggleAttribute("data-lively", a.background === "reactive" && !soft);
  root.toggleAttribute("data-lift", a.effects.hoverLift);
}
