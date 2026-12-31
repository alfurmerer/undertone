import { describe, expect, it, vi } from "vitest";

vi.mock("@/i18n", () => ({
  t: (text: string, v?: Record<string, unknown>) => text.replace(/\{(\w+)\}/g, (_, k: string) => String(v?.[k])),
}));

import { ago, bytes, coverUrl, duration, longDuration, quality, setArtKey } from "./format";
import type { Track } from "./types";

const track = (t: Partial<Track>) => t as Track;

describe("formatting", () => {
  it("writes durations", () => {
    expect(duration(61_400)).toBe("1:01");
    expect(duration(3_725_000)).toBe("1:02:05");
    expect(duration(null)).toBe("");
    expect(longDuration(192 * 60_000)).toBe("3 h 12 min");
  });

  it("writes sizes", () => {
    expect([bytes(512), bytes(1536), bytes(20_000_000), bytes(1_050_000_000)]).toEqual(["512 B", "1.5 KB", "19 MB", "1.0 GB"]);
  });

  it("only gives lossless files a sample format", () => {
    expect(quality(track({ codec: "FLAC", sampleRate: 96_000, bitDepth: 24 }))).toBe("FLAC 24/96");
    expect(quality(track({ codec: "FLAC", sampleRate: 44_100, bitDepth: 16 }))).toBe("FLAC 16/44.1");
    expect(quality(track({ codec: "MP3", sampleRate: 44_100, bitrateKbps: 320 }))).toBe("MP3 320");
  });

  it("says when something happened", () => {
    const now = Date.UTC(2025, 5, 10);
    expect(ago(now - 30_000, now)).toBe("Just now");
    expect(ago(now - 5 * 3_600_000, now)).toBe("5 h ago");
    expect(ago(now - 25 * 3_600_000, now)).toBe("Yesterday");
  });

  it("sends web covers through the cache", () => {
    setArtKey("0f");
    expect(coverUrl("https://a.b/c?d=e", "s")).toBe("http://art.localhost/remote?s=s&k=0f&u=https%3A%2F%2Fa.b%2Fc%3Fd%3De");
    expect(coverUrl("a0123", "m")).toBe("http://art.localhost/a0123?s=m&k=0f");
  });
});
