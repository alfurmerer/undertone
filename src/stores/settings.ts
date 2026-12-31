import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";
import { setLanguage, t } from "@/i18n";
import { api, errorText } from "@/services/api";
import { setArtKey } from "@/services/format";
import type { Palette, Preset, Settings, Startup } from "@/services/types";
import { adopt, type Appearance, DEFAULTS, type Interface, INTERFACES, resolveAppearance, switchTo } from "@/themes/appearance";
import { applyTheme, isLight, onSystemThemeChange } from "@/themes/apply";
import { openDialog, toast } from "./ui";

type Deep<T> = T extends unknown[] ? T : T extends object ? { [K in keyof T]?: Deep<T[K]> } : T;

interface State {
  settings: Settings;
  appearance: Appearance;
  presets: Preset[];
  /** Colours of the current cover, if there is one. */
  palette: Palette | null;
  version: string;
  musicDir: string | null;
  /** "windows", "android", "ios" and so on. */
  platform: string;
  language: string;
}

export const useSettings = create<State>(() => ({
  settings: null as unknown as Settings,
  appearance: DEFAULTS,
  presets: [],
  palette: null,
  version: "",
  musicDir: null,
  platform: "windows",
  language: "en",
}));

/** Phones and tablets, which have no windows, tray or folders to choose. */
export const isMobile = () => ["android", "ios"].includes(useSettings.getState().platform);

const isObject = (v: unknown): v is Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v);

/** Merges like the backend does: objects by key, everything else replaced. */
export function merge<T>(target: T, patch: unknown): T {
  if (!isObject(target) || !isObject(patch)) return patch as T;
  const out: Record<string, unknown> = { ...target };
  for (const [key, value] of Object.entries(patch)) {
    out[key] = isObject(value) ? merge(isObject(out[key]) ? out[key] : {}, value) : value;
  }
  return out as T;
}

let pending: Record<string, unknown> = {};
let timer: number | undefined;

function accept(settings: Settings): void {
  useSettings.setState({ settings, appearance: resolveAppearance(settings.appearance) });
  const { language } = settings.general;
  if (language !== useSettings.getState().language) {
    void setLanguage(language).then(() => useSettings.setState({ language }));
  }
}

async function save(): Promise<void> {
  clearTimeout(timer);
  timer = undefined;
  const patch = pending;
  pending = {};
  try {
    const saved = await api.patchSettings(patch);
    if (timer === undefined) accept(saved);
  } catch (e) {
    toast(errorText(e), "error");
    accept((await api.startup()).settings);
  }
}

/** Shows a change at once and saves it shortly after, so sliders stay smooth. */
export function patchSettings(patch: Deep<Settings>, wait = 250): void {
  pending = merge(pending, patch);
  accept(merge(useSettings.getState().settings, patch));
  clearTimeout(timer);
  timer = window.setTimeout(() => void save(), wait);
}

export function patchAppearance(patch: Deep<Appearance>): void {
  patchSettings({ appearance: patch as Record<string, unknown> });
}

/** Switches between the interfaces. The first time the panels float, the
 *  listener is asked for the key that hides them. */
export function chooseInterface(to: Interface): void {
  patchSettings({ appearance: switchTo(to, useSettings.getState().settings.appearance) }, 0);
  if (to === "islands" && !useSettings.getState().appearance.islands.asked) openDialog({ type: "toggleKey" });
}

/** Returns to the look the current interface came with. The listener's name,
 *  greetings and floating panels stay. A null tells the backend to drop the key. */
export function resetAppearance(): void {
  const { settings, appearance: { interface: now } } = useSettings.getState();
  const { welcome, islands } = settings.appearance;
  const cleared = Object.fromEntries(Object.keys(settings.appearance).map((k) => [k, null]));
  const kept = { ...INTERFACES[now], interface: now, ...(welcome ? { welcome } : {}), ...(islands ? { islands } : {}) };
  pending = merge(pending, { appearance: { ...cleared, ...kept } });
  accept({ ...settings, appearance: kept });
  void save();
}

export async function initSettings(): Promise<Startup> {
  const startup = await api.startup();
  setArtKey(startup.artKey);
  await setLanguage(startup.settings.general.language);
  useSettings.setState({
    presets: startup.presets,
    version: startup.version,
    musicDir: startup.musicDir,
    platform: startup.platform,
    language: startup.settings.general.language,
  });
  accept(startup.settings);
  const first = adopt(startup.settings.appearance);
  if (Object.keys(first).length) patchSettings({ appearance: first }, 0);

  let light: boolean | undefined;
  const theme = () => {
    const { appearance, palette } = useSettings.getState();
    applyTheme(appearance, palette);
    if (isMobile() && isLight(appearance) !== light) {
      light = isLight(appearance);
      void api.phoneTheme(light);
    }
  };
  theme();
  useSettings.subscribe((now, before) => {
    if (now.appearance !== before.appearance || now.palette !== before.palette) theme();
  });
  onSystemThemeChange(theme);
  // The other window may change settings too. Our own unsaved ones win.
  void listen<Settings>("settings", ({ payload }) => {
    if (timer === undefined) accept(payload);
  });
  return startup;
}


export function savePreset(kind: Preset["kind"], name: string, data: object): void {
  api.savePreset(kind, name, data).then(
    (presets) => {
      useSettings.setState({ presets });
      toast(t("Saved {name}.", { name: name.trim() }));
    },
    (e) => toast(errorText(e), "error"),
  );
}

export function deletePreset(id: number): void {
  api.deletePreset(id).then(
    (presets) => useSettings.setState({ presets }),
    (e) => toast(errorText(e), "error"),
  );
}
