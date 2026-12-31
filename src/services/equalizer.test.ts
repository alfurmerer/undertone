import { describe, expect, it } from "vitest";
import { applyCurve, CURVES, curveName, decibels, FREQUENCIES, hertz } from "./equalizer";

const flat = {
  enabled: false, preampDb: 3, bassDb: 2, trebleDb: 1, bands: FREQUENCIES.map(() => ({ freq: 500, gainDb: 9, q: 1.4 })),
};

describe("equalizer curves", () => {
  it("cover all ten bands within the allowed range", () => {
    for (const c of CURVES) {
      expect(c.gains, c.name).toHaveLength(10);
      expect(Math.max(...c.gains.map(Math.abs)), c.name).toBeLessThanOrEqual(12);
    }
  });

  it("leave headroom for the largest boost and are recognised afterwards", () => {
    for (const c of CURVES) {
      const eq = applyCurve(flat, c.gains);
      expect(eq.preampDb + Math.max(...c.gains)).toBeLessThanOrEqual(0.001);
      expect(eq.bands[0]).toMatchObject({ freq: 31, q: 1.4 });
      expect(curveName(eq)).toBe(c.name);
    }
    expect(curveName(flat)).toBeNull();
  });

  it("writes short labels", () => {
    expect([hertz(62), hertz(1500), hertz(16000), decibels(2), decibels(-1.55), decibels(0)]).toEqual(["62", "1.5k", "16k", "+2", "-1.6", "0"]);
  });
});
