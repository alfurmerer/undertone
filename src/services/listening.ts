// Turns listening time per day into the bars of a chart.

import type { Bar } from "@/components/Bars";

const DAY = 86_400_000;

/** The calendar day `back` days before `today`, safe across clock changes. */
const dayBefore = (today: Date, back: number) => new Date(today.getFullYear(), today.getMonth(), today.getDate() - back);

/** One bar a day for a month, one a week for a season, and one a month beyond. */
export function periods(daily: number[], today: Date, language: string): Bar[] {
  const say = (d: Date, options: Intl.DateTimeFormatOptions) => d.toLocaleDateString(language, options);
  const at = (i: number) => dayBefore(today, daily.length - 1 - i);
  if (daily.length <= 31) {
    return daily.map((value, i) => ({
      value,
      name: say(at(i), { weekday: "short", day: "numeric", month: "short" }),
      label: daily.length <= 7 ? say(at(i), { weekday: "short" }) : (daily.length - 1 - i) % 7 === 0 ? say(at(i), { day: "numeric", month: "short" }) : undefined,
    }));
  }
  if (daily.length <= 120) {
    const weeks: Bar[] = [];
    for (let end = daily.length; end > 0; end -= 7) {
      const start = Math.max(0, end - 7);
      const from = say(at(start), { day: "numeric", month: "short" });
      weeks.unshift({
        value: daily.slice(start, end).reduce((a, b) => a + b, 0),
        name: `${from} – ${say(at(end - 1), { day: "numeric", month: "short" })}`,
        label: weeks.length % 3 === 0 ? from : undefined,
      });
    }
    return weeks;
  }
  const months = new Map<string, Bar>();
  daily.forEach((value, i) => {
    const d = at(i);
    const key = `${d.getFullYear()} ${d.getMonth()}`;
    const bar = months.get(key) ?? { value: 0, name: say(d, { month: "long", year: "numeric" }), label: say(d, { month: "short" }) };
    bar.value += value;
    months.set(key, bar);
  });
  const all = [...months.values()];
  // Too many names would run into each other.
  const every = Math.ceil(all.length / 13);
  return all.map((bar, i) => ((all.length - 1 - i) % every ? { ...bar, label: undefined } : bar));
}

/** Listening time per day of the week, from the first day of the week on. */
export function weekdays(daily: number[], today: Date, language: string): Bar[] {
  const sums = Array<number>(7).fill(0);
  daily.forEach((value, i) => (sums[dayBefore(today, daily.length - 1 - i).getDay()]! += value));
  // The fourth of January 1970 was a Sunday.
  const name = (day: number, weekday: "short" | "long") => new Date((3 + day) * DAY).toLocaleDateString(language, { weekday, timeZone: "UTC" });
  return [1, 2, 3, 4, 5, 6, 0].map((day) => ({ value: sums[day]!, name: name(day, "long"), label: name(day, "short") }));
}
