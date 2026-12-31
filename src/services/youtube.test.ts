import { describe, expect, it, vi } from "vitest";
vi.mock("@/i18n", () => ({ t: (text: string) => text }));

import { readNews, youTubeAddress } from "./youtube";

describe("YouTube's player", () => {
  it("says what it is doing", () => {
    const say = (event: string, info: unknown) => readNews(JSON.stringify({ event, info }));
    expect(say("infoDelivery", { playerState: 1, currentTime: 2.5, duration: 60 })).toEqual({ state: "playing", secs: 2.5, durationSecs: 60 });
    expect(say("infoDelivery", { playerState: 0 })).toEqual({ state: "ended" });
    expect(say("infoDelivery", { duration: 0 })).toEqual({});
    expect(say("onError", 150)).toEqual({ error: 150 });
  });
  it("is not believed about anything else", () => {
    for (const data of ["{", "null", "3", { event: "onError" }, undefined, JSON.stringify({ event: "infoDelivery" })]) expect(readNews(data)).toBeNull();
  });
  it("gets an address that cannot be broken out of", () => {
    vi.stubGlobal("location", { origin: "http://tauri.localhost" });
    const url = new URL(youTubeAddress("../a?b", 61.9));
    expect(url.pathname).toBe("/embed/..%2Fa%3Fb");
    expect([url.searchParams.get("start"), url.searchParams.get("origin")]).toEqual(["61", "http://tauri.localhost"]);
  });
});
