// The stream of audio measurements from the backend, shared by every
// visualiser in this window.

import { api } from "@/services/api";

export const BANDS = 48;
export const POINTS = 96;

/** All values run from 0 to 1, except `wave`, which is -1 to 1. */
export interface Frame {
  level: number;
  bass: number;
  mid: number;
  treble: number;
  beat: number;
  bands: Float32Array;
  wave: Float32Array;
}

export const emptyFrame = (): Frame => ({
  level: 0, bass: 0, mid: 0, treble: 0, beat: 0, bands: new Float32Array(BANDS), wave: new Float32Array(POINTS),
});

export function decode(data: Uint8Array, into: Frame): void {
  const at = (i: number) => (data[i] ?? 0) / 255;
  into.level = at(0);
  into.bass = at(1);
  into.mid = at(2);
  into.treble = at(3);
  into.beat = at(4);
  for (let i = 0; i < BANDS; i++) into.bands[i] = at(5 + i);
  for (let i = 0; i < POINTS; i++) into.wave[i] = ((data[5 + BANDS + i] ?? 128) - 128) / 127;
}

/** Moves `now` towards `target`: quickly up, slowly down, like a real meter. */
export function approach(now: Frame, target: Frame, seconds: number, gain: number): void {
  const up = 1 - Math.exp(-seconds * 28);
  const down = 1 - Math.exp(-seconds * 9);
  const step = (a: number, b: number) => a + (b - a) * (b > a ? up : down);
  const lift = (v: number) => Math.min(1, v * gain);
  now.level = step(now.level, lift(target.level));
  now.bass = step(now.bass, lift(target.bass));
  now.mid = step(now.mid, lift(target.mid));
  now.treble = step(now.treble, lift(target.treble));
  now.beat = step(now.beat, lift(target.beat));
  for (let i = 0; i < BANDS; i++) now.bands[i] = step(now.bands[i]!, lift(target.bands[i]!));
  for (let i = 0; i < POINTS; i++) now.wave[i]! += (Math.max(-1, Math.min(1, target.wave[i]! * gain)) - now.wave[i]!) * up;
}

export const latest: Frame = emptyFrame();
let lastArrival = 0;
/** Whether music has been moving within the last moment. */
export const isLive = () => performance.now() - lastArrival < 400;

const listeners = new Set<() => void>();
let stream: Promise<number> | null = null;
let stopTimer: number | undefined;

function receive(data: ArrayBuffer | number[]): void {
  decode(data instanceof ArrayBuffer ? new Uint8Array(data) : Uint8Array.from(data), latest);
  lastArrival = performance.now();
  for (const wake of listeners) wake();
}

/** `wake` runs whenever a frame arrives. The backend only measures while
 *  somebody listens. */
export function listen(wake: () => void): () => void {
  listeners.add(wake);
  clearTimeout(stopTimer);
  stream ??= api.visualizerStart(receive);
  return () => {
    listeners.delete(wake);
    if (listeners.size) return;
    // Switching styles unsubscribes for an instant; do not restart for that.
    clearTimeout(stopTimer);
    stopTimer = window.setTimeout(() => {
      const ending = stream;
      stream = null;
      void ending?.then((id) => api.visualizerStop(id));
    }, 500);
  };
}
