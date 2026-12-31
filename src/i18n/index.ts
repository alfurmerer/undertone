// Interface language. English text is the key, so the code reads naturally
// and a missing translation simply shows in English.

import { useSettings } from "@/stores/settings";

type Dictionary = Record<string, string>;

export const LANGUAGES = [
  { id: "en", name: "English" },
  { id: "it", name: "Italiano" },
];

const loaders: Record<string, () => Promise<{ default: Dictionary }>> = {
  it: () => import("./it"),
};

let current: Dictionary = {};
let language = "en";

export async function setLanguage(id: string): Promise<void> {
  current = loaders[id] ? (await loaders[id]()).default : {};
  language = id;
  document.documentElement.lang = id;
}

/** Translates and fills `{name}` gaps. */
export function t(text: string, values?: Record<string, string | number>): string {
  const found = current[text] ?? text;
  return values ? found.replace(/\{(\w+)\}/g, (gap, name: string) => String(values[name] ?? gap)) : found;
}

/** "1 song" or "12 songs"; both forms are looked up on their own. */
export function plural(count: number, one: string, many: string): string {
  return t(count === 1 ? one : many, { n: count.toLocaleString(language) });
}

/** Re-renders a component when the language changes. */
export function useLanguage(): string {
  return useSettings((s) => s.language);
}
