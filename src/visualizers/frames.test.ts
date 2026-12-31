import { describe, expect, it, vi } from "vitest";

vi.mock("@/services/api", () => ({ api: {} }));

import { approach, BANDS, decode, emptyFrame, POINTS } from "./frames";

describe("visualiser frames", () => {
  it("reads the layout the backend writes", () => {
    const data = new Uint8Array(5 + BANDS + POINTS).fill(128);
    data.set([255, 51, 0, 0, 102, 255]);
    data[5 + BANDS] = 255;
    const f = emptyFrame();
    decode(data, f);
    expect([f.level, f.bass, f.beat, f.bands[0], f.wave[0], f.wave[1]]).toEqual([1, 0.2, 0.4, 1, 1, 0]);
  });

  it("rises faster than it falls and never exceeds full scale", () => {
    const [now, loud] = [emptyFrame(), { ...emptyFrame(), level: 1 }];
    approach(now, loud, 0.03, 2);
    const rise = now.level;
    expect(rise).toBeGreaterThan(0.5);
    expect(rise).toBeLessThanOrEqual(1);
    now.level = 1;
    approach(now, emptyFrame(), 0.03, 1);
    expect(1 - now.level).toBeLessThan(rise);
  });
});
