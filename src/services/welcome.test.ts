import { describe, expect, it, vi } from "vitest";
import { DEFAULTS } from "@/themes/appearance";

vi.mock("@/i18n", () => ({ t: (text: string) => text }));
const { choose, fontFamily, partOf, say } = await import("./welcome");

const w = { ...DEFAULTS.welcome };
/** Hands out the given numbers in turn, then repeats the last. */
const dice = (...n: number[]) => () => (n.length > 1 ? n.shift()! : n[0]!);
const at = (hour: number, minute = 0) => new Date(2026, 5, 10, hour, minute);

describe("welcome", () => {
  it("follows the hour", () => {
    expect([3, 5, 12, 18, 22].map(partOf)).toEqual(["night", "morning", "afternoon", "evening", "late"]);
    const plain = { ...w, varied: false };
    expect(say(choose(plain, at(9)), "Sam")).toBe("Good morning, Sam");
    expect(say(choose(plain, at(3)), "Sam")).toBe("Still up, Sam?");
    expect(say(choose(plain, at(3)), " ")).toBe("Still up?");
  });

  it("does not repeat itself", () => {
    for (let i = 0; i < 300; i++) {
      const first = choose(w, at(14));
      expect(choose(w, at(14), Math.random, first.text).text).not.toBe(first.text);
    }
  });

  it("knows special days, unless surprises are off", () => {
    const eve = new Date(2026, 11, 31, 20);
    expect(say(choose(w, eve, dice(0)), "Sam")).toBe("One last song this year, Sam?");
    const said = Array.from({ length: 200 }, () => choose({ ...w, surprises: false }, eve).text);
    expect(said).not.toContain("One last song this year");
  });

  it("uses the listener's own words", () => {
    const own = { ...w, surprises: false, own: ["Let's go, {name}!", " "] };
    const mine = choose(own, at(9), dice(0));
    expect(say(mine, "Sam")).toBe("Let's go, Sam!");
    expect(say(mine, "")).toBe("Let's go!");
  });

  it("cannot be given styles through a font name", () => {
    expect(fontFamily({ ...w, font: "own", ownFont: 'Papyrus"; color: red' })).toMatch(/^"Papyrus color: red", /);
    expect(fontFamily({ ...w, font: "own", ownFont: "" })).toBe(fontFamily(w));
  });
});
