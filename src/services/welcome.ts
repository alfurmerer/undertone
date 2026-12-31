// What Home says when it opens: something for the hour, the day, or just for fun.

import { t } from "@/i18n";
import type { Welcome, WelcomeFont } from "@/themes/appearance";

export interface Greeting {
  text: string;
  /** What follows the name, or the text if there is none. */
  end?: string;
  /** Does not take a name. */
  alone?: boolean;
  /** Written by the listener, so never translated. */
  own?: boolean;
}

export type Part = "night" | "morning" | "afternoon" | "evening" | "late";

export function partOf(hour: number): Part {
  return hour < 5 ? "night" : hour < 12 ? "morning" : hour < 18 ? "afternoon" : hour < 22 ? "evening" : "late";
}

/** The first of each is the plain one. */
const HOURS: Record<Part, Greeting[]> = {
  night: [
    { text: "Still up", end: "?" },
    { text: "The night is yours" },
    { text: "Quiet hours" },
    { text: "Can't sleep", end: "?" },
  ],
  morning: [
    { text: "Good morning" },
    { text: "Morning" },
    { text: "Rise and shine" },
    { text: "A fresh start" },
    { text: "Coffee first, then music", alone: true },
  ],
  afternoon: [
    { text: "Good afternoon" },
    { text: "Afternoon" },
    { text: "Halfway there" },
    { text: "Time for a break", end: "?" },
  ],
  evening: [
    { text: "Good evening" },
    { text: "Evening" },
    { text: "Time to unwind" },
    { text: "How was your day", end: "?" },
  ],
  late: [
    { text: "Good evening" },
    { text: "One more song", end: "?" },
    { text: "Lights down, volume up", alone: true },
    { text: "Winding down", end: "?" },
  ],
};

const ANY: Greeting[] = [
  { text: "Welcome back" },
  { text: "Good to see you" },
  { text: "Hello again" },
  { text: "Hi" },
  { text: "What are we playing", end: "?" },
  { text: "Ready when you are" },
  { text: "Where were we", end: "?" },
  { text: "Press play" },
];

const DAYS: Partial<Record<number, Greeting[]>> = {
  0: [{ text: "Slow Sunday" }, { text: "Happy Sunday" }],
  1: [{ text: "New week, new songs", alone: true }],
  5: [{ text: "Happy Friday" }, { text: "Nearly the weekend" }],
  6: [{ text: "Happy Saturday" }],
};

/** Surprises for certain dates and minutes. */
const MOMENTS: { when: (d: Date) => boolean; say: Greeting }[] = [
  { when: (d) => on(d, 1, 1), say: { text: "Happy New Year", end: "!" } },
  { when: (d) => on(d, 12, 31), say: { text: "One last song this year", end: "?" } },
  { when: (d) => on(d, 12, 24) || on(d, 12, 25), say: { text: "Happy holidays" } },
  { when: (d) => on(d, 10, 31), say: { text: "Something wicked this way plays", alone: true } },
  { when: (d) => on(d, 4, 1), say: { text: "Now playing: silence. Just kidding", alone: true } },
  { when: (d) => on(d, 5, 4), say: { text: "May the fourth be with your playlist", alone: true } },
  { when: (d) => on(d, 3, 14), say: { text: "3.14159 songs to go", alone: true } },
  { when: (d) => on(d, 6, 21), say: { text: "Happy World Music Day" } },
  { when: (d) => d.getDay() === 5 && d.getDate() === 13, say: { text: "Friday the 13th. Play it loud", alone: true } },
  { when: (d) => d.getHours() % 12 === 11 && d.getMinutes() === 11, say: { text: "11:11. Make a wish" } },
  { when: (d) => d.getHours() === 4 && d.getMinutes() === 4, say: { text: "4:04. Sleep not found", alone: true } },
  { when: (d) => d.getHours() === 3 && d.getMinutes() < 34 && d.getMinutes() > 30, say: { text: "Nothing good happens at 3 a.m. Except this", alone: true } },
];

const EGGS: Greeting[] = [
  { text: "This one goes to eleven", alone: true },
  { text: "I'm afraid I can't stop the music" },
  { text: "Have you tried turning it up and on again", end: "?" },
  { text: "Shaken, not shuffled", alone: true },
  { text: "Beep boop. I mean, hello" },
  { text: "Plot twist: you are the DJ", alone: true },
  { text: "The neighbours like this one too", alone: true },
  { text: "Your headphones missed you" },
  { text: "Loading witty greeting…", alone: true },
  { text: "You again", end: "?" },
  { text: "Look who's back" },
  { text: "Achievement unlocked: excellent taste", alone: true },
];

const on = (d: Date, month: number, day: number) => d.getMonth() + 1 === month && d.getDate() === day;

const pick = <T>(from: T[], random: () => number): T => from[Math.min(from.length - 1, Math.floor(random() * from.length))]!;

/** Chooses what to say. `last` is not said twice in a row. */
export function choose(w: Welcome, now: Date, random: () => number = Math.random, last?: string): Greeting {
  const plain = HOURS[partOf(now.getHours())][0]!;
  const own: Greeting[] = w.own.filter((x) => x.trim()).map((text) => ({ text, own: true }));
  const fresh = (all: Greeting[]) => {
    const others = all.filter((g) => g.text !== last);
    return pick(others.length ? others : all, random);
  };
  if (!w.varied) return plain;
  if (w.surprises) {
    const moments = MOMENTS.filter((m) => m.when(now)).map((m) => m.say);
    if (moments.length && random() < 0.6) return fresh(moments);
    if (random() < 0.09) return fresh(EGGS);
  }
  // The listener's own words come up about every other time.
  if (own.length && random() < 0.5) return fresh(own);
  // The hour counts twice, so that it is heard more often than the rest.
  const hour = HOURS[partOf(now.getHours())];
  return fresh([...hour, ...hour, ...ANY, ...(DAYS[now.getDay()] ?? [])]);
}

/** The greeting as it is shown. */
export function say(g: Greeting, name: string): string {
  const who = name.trim();
  if (g.own) return who ? g.text.replaceAll("{name}", who) : g.text.replace(/[,\s]*\{name\}/g, "").trim();
  return t(g.text) + (who && !g.alone ? `, ${who}` : "") + (g.end ?? "");
}

const LAST = "undertone.welcome";
let current: { greeting: Greeting; key: string } | null = null;

/** The greeting for as long as this window is open. It changes with the part
 *  of the day, with the settings it depends on, and when asked for another. */
export function greeting(w: Welcome, now = new Date(), another = false): Greeting {
  const key = [partOf(now.getHours()), w.varied, w.surprises, ...w.own].join("\n");
  if (!current || current.key !== key || another) {
    let last: string | undefined;
    try {
      last = localStorage.getItem(LAST) ?? undefined;
    } catch { /* without storage, one may repeat */ }
    current = { greeting: choose(w, now, Math.random, current?.greeting.text ?? last), key };
    try {
      localStorage.setItem(LAST, current.greeting.text);
    } catch { /* as above */ }
  }
  return current.greeting;
}

const SANS = 'var(--font-sans, "Hanken Grotesk Variable"), sans-serif';

/** Fonts for the welcome. Each file loads only when it is chosen. */
export const FONTS: { id: WelcomeFont; name: string; family: string; load?: () => Promise<unknown> }[] = [
  { id: "app", name: "Like the app", family: SANS },
  { id: "instrument", name: "Instrument Serif", family: '"Instrument Serif", serif', load: () => import("@fontsource/instrument-serif/400.css") },
  { id: "fraunces", name: "Fraunces", family: '"Fraunces Variable", serif', load: () => import("@fontsource-variable/fraunces/wght.css") },
  { id: "grotesk", name: "Space Grotesk", family: '"Space Grotesk Variable", sans-serif', load: () => import("@fontsource-variable/space-grotesk/wght.css") },
  { id: "unbounded", name: "Unbounded", family: '"Unbounded Variable", sans-serif', load: () => import("@fontsource-variable/unbounded/wght.css") },
  { id: "caveat", name: "Caveat", family: '"Caveat Variable", cursive', load: () => import("@fontsource-variable/caveat/wght.css") },
  { id: "mono", name: "JetBrains Mono", family: '"JetBrains Mono Variable", monospace', load: () => import("@fontsource-variable/jetbrains-mono/wght.css") },
  { id: "own", name: "A font on this device", family: SANS },
];

export function fontFamily(w: Welcome): string {
  const own = w.ownFont.replace(/["\\;{}]/g, "").trim();
  if (w.font === "own" && own) return `"${own}", ${SANS}`;
  return FONTS.find((f) => f.id === w.font)?.family ?? SANS;
}
