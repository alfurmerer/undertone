import { describe, expect, it } from "vitest";
import { currentLine, parseLyrics } from "./lyrics";

describe("lyrics", () => {
  it("orders repeated lines and applies the offset", () => {
    const lines = parseLyrics("[ar:Someone]\n[offset:500]\n[00:10.50][01:00.00]Chorus\n[00:05]Start\n");
    expect(lines).toEqual([
      { secs: 4.5, text: "Start" },
      { secs: 10, text: "Chorus" },
      { secs: 59.5, text: "Chorus" },
    ]);
  });

  it("keeps plain text as it is", () => {
    expect(parseLyrics("\n\nOne\n\nTwo\n").map((l) => l.text)).toEqual(["One", "", "Two"]);
  });

  it("finds the line being sung", () => {
    const lines = parseLyrics("[00:05]a\n[00:10]b");
    expect([0, 5, 9.9, 10, 99].map((s) => currentLine(lines, s))).toEqual([-1, 0, 0, 1, 1]);
  });
});
