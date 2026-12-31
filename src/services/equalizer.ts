// Ready-made equalizer curves for the ten standard bands.

import type { Equalizer } from "./types";

export const FREQUENCIES = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

export const CURVES: { name: string; gains: number[] }[] = [
  { name: "Flat", gains: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] },
  { name: "Warm", gains: [3, 3, 2.5, 1.5, 0.5, 0, -0.5, -1, -1.5, -2] },
  { name: "Bright", gains: [-1.5, -1, -0.5, 0, 0, 0.5, 1.5, 2.5, 3.5, 4] },
  { name: "Deep bass", gains: [6, 5.5, 4, 2, 0, -0.5, 0, 0, 0, 0] },
  { name: "Voices", gains: [-4, -3, -1.5, 0, 2, 3.5, 3.5, 2, 0, -1] },
  { name: "Rock", gains: [4, 3, 1.5, 0, -1, -0.5, 1, 2.5, 3, 3] },
  { name: "Electronic", gains: [5, 4, 1.5, 0, -1.5, 0.5, 0, 1.5, 3.5, 4] },
  { name: "Acoustic", gains: [2.5, 2, 1.5, 0.5, 1, 1, 1.5, 2, 1.5, 1] },
  { name: "Late night", gains: [-5, -4, -2, 0, 1.5, 2, 1.5, 0, -1.5, -3] },
];

/** Applies a curve and lowers the whole signal by its highest boost, so
 *  that loud passages do not distort. */
export function applyCurve(eq: Equalizer, gains: number[]): Equalizer {
  return {
    ...eq,
    enabled: true,
    bassDb: 0,
    trebleDb: 0,
    preampDb: -Math.max(0, ...gains) || 0,
    bands: FREQUENCIES.map((freq, i) => ({ freq, gainDb: gains[i] ?? 0, q: eq.bands[i]?.q ?? 1 })),
  };
}

export function curveName(eq: Equalizer): string | null {
  const standard = eq.bassDb === 0 && eq.trebleDb === 0 && eq.bands.every((b, i) => b.freq === FREQUENCIES[i]);
  if (!standard) return null;
  return CURVES.find((c) => c.gains.every((g, i) => Math.abs(g - eq.bands[i]!.gainDb) < 0.05))?.name ?? null;
}

export const hertz = (f: number) => (f >= 1000 ? `${Number((f / 1000).toFixed(1))}k` : String(Math.round(f)));
export const decibels = (g: number) => `${g > 0 ? "+" : ""}${Number(g.toFixed(1))}`;
