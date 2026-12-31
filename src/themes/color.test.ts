import { describe, expect, it } from "vitest";
import { contrast, format, inkOn, mix, parse, readable } from "./color";

describe("colours", () => {
  it("round-trips and falls back on nonsense", () => {
    expect(format(parse("#12ab9f"))).toBe("#12ab9f");
    expect(parse("red")).toEqual([0x74, 0xd8, 0xc4]);
  });

  it("measures contrast like WCAG does", () => {
    expect(contrast("#000000", "#ffffff")).toBeCloseTo(21, 1);
    expect(contrast("#777777", "#777777")).toBe(1);
  });

  it("makes any accent readable on dark and light", () => {
    for (const color of ["#000000", "#1a1a80", "#ffffff", "#ffee00", "#ff0040"]) {
      expect(contrast(readable(color, "#0b1013", 4.5), "#0b1013")).toBeGreaterThanOrEqual(4.5);
      expect(contrast(readable(color, "#eef2f1", 4.5), "#eef2f1")).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("picks legible ink and mixes evenly", () => {
    expect(inkOn("#ffe066")).toBe("#0b1013");
    expect(inkOn("#102040")).toBe("#ffffff");
    expect(mix("#000000", "#ffffff", 0.5)).toBe("#808080");
  });
});
