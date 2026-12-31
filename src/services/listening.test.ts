import { describe, expect, it } from "vitest";
import { periods, weekdays } from "./listening";

// A Thursday.
const today = new Date(2026, 11, 31, 9);

describe("listening charts", () => {
  it("shows days, then weeks, then months", () => {
    const week = periods([1, 2, 3, 4, 5, 6, 7], today, "en");
    expect(week.map((b) => b.label)).toEqual(["Fri", "Sat", "Sun", "Mon", "Tue", "Wed", "Thu"]);
    const season = periods(Array(90).fill(1), today, "en");
    expect(season).toHaveLength(13);
    expect(season.at(-1)).toMatchObject({ value: 7, name: "Dec 25 – Dec 31" });
    expect(season[0]!.value).toBe(6);
    const year = periods(Array(365).fill(1), today, "en");
    expect(year).toHaveLength(12);
    expect(year[0]).toMatchObject({ label: "Jan", value: 31 });
    expect(year.reduce((sum, b) => sum + b.value, 0)).toBe(365);
  });

  it("adds up the days of the week from Monday", () => {
    const bars = weekdays([0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 9], today, "en");
    expect(bars.map((b) => b.label)).toEqual(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]);
    expect(bars.map((b) => b.value)).toEqual([0, 0, 0, 9, 5, 0, 0]);
  });
});
