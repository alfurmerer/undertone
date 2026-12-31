import { describe, expect, it } from "vitest";
import { boxOf, type IslandId, keyFrom, keyName, placeOf, usual } from "./islands";

const ALL: IslandId[] = ["side", "main", "queue", "player"];

describe("floating islands", () => {
  it("fit on every screen without covering each other", () => {
    for (const s of [{ w: 1920, h: 1032 }, { w: 1366, h: 728 }, { w: 1280, h: 680 }, { w: 3440, h: 1392 }, { w: 1080, h: 1872 }]) {
      const boxes = ALL.map((id) => usual(id, s));
      for (const b of boxes) {
        expect(b.x).toBeGreaterThanOrEqual(0);
        expect(b.y).toBeGreaterThanOrEqual(0);
        expect(b.x + b.w).toBeLessThanOrEqual(s.w);
        expect(b.y + b.h).toBeLessThanOrEqual(s.h);
      }
      boxes.forEach((a, i) => boxes.slice(i + 1).forEach((b) => {
        expect(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y).toBe(true);
      }));
    }
  });

  it("keep their place, and stay on a smaller screen", () => {
    const s = { w: 1920, h: 1032 };
    const box = { x: 1500, y: 600, w: 400, h: 400 };
    const place = placeOf(box, s);
    const back = boxOf("queue", place, s);
    expect(Math.abs(back.x - box.x)).toBeLessThan(0.1);
    const small = boxOf("main", place, { w: 800, h: 500 });
    expect(small.x + small.w).toBeLessThanOrEqual(800);
    expect(small.w).toBe(460);
    expect(boxOf("side", [Number.NaN, 0, 0, 0], s)).toEqual(usual("side", s));
  });

  it("names keys", () => {
    const key = (code: string, more = {}) => keyFrom({ code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...more });
    expect(key("ControlLeft", { ctrlKey: true })).toBeNull();
    expect(key("KeyU", { ctrlKey: true, altKey: true })).toBe("Control+Alt+KeyU");
    expect(keyName("Control+Alt+KeyU")).toBe("Ctrl + Alt + U");
    expect(keyName(key("F8")!)).toBe("F8");
  });
});
