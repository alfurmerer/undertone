// Visualisers drawn with the 2D canvas.

import { BANDS, type Frame, POINTS } from "./frames";

export interface Colors {
  accent: string;
  second: string;
  third: string;
  base: string;
  light: boolean;
  /** Colours to spread over a whole drawing, for the rainbow accent. */
  rainbow?: string[];
}

export type Draw = (ctx: CanvasRenderingContext2D, w: number, h: number, f: Frame, c: Colors, seconds: number) => void;

function gradient(ctx: CanvasRenderingContext2D, x0: number, y0: number, x1: number, y1: number, ...stops: string[]) {
  const g = ctx.createLinearGradient(x0, y0, x1, y1);
  stops.forEach((s, i) => g.addColorStop(i / (stops.length - 1), s));
  return g;
}

/** As many bars as fit at a comfortable width, each an average of its bands. */
function barLayout(w: number): { count: number; width: number; step: number } {
  const count = Math.max(8, Math.min(BANDS, Math.floor(w / 7)));
  const step = w / count;
  return { count, step, width: Math.max(2, step * 0.62) };
}

function band(f: Frame, i: number, count: number): number {
  const at = (i / count) * BANDS;
  const next = Math.min(BANDS - 1, Math.ceil(at));
  return (f.bands[Math.floor(at)]! + f.bands[next]!) / 2;
}

function bars(): Draw {
  const peaks = new Float32Array(BANDS);
  return (ctx, w, h, f, c, seconds) => {
    const { count, step, width } = barLayout(w);
    ctx.fillStyle = c.rainbow ? gradient(ctx, 0, 0, w, 0, ...c.rainbow) : gradient(ctx, 0, h, 0, 0, c.accent, c.second);
    ctx.beginPath();
    for (let i = 0; i < count; i++) {
      const height = Math.max(width, band(f, i, count) * h * 0.94);
      ctx.roundRect(i * step + (step - width) / 2, h - height, width, height, width / 2);
      peaks[i] = Math.max(height / h, peaks[i]! - seconds * 0.35);
    }
    ctx.fill();
    if (h < 60) return;
    ctx.globalAlpha = 0.65;
    ctx.fillStyle = c.accent;
    for (let i = 0; i < count; i++) {
      if (peaks[i]! * h > width * 2) ctx.fillRect(i * step + (step - width) / 2, h - peaks[i]! * h - 5, width, 2);
    }
    ctx.globalAlpha = 1;
  };
}

function mirror(): Draw {
  return (ctx, w, h, f, c) => {
    const { step, width } = barLayout(w);
    const half = Math.floor(w / step / 2);
    ctx.fillStyle = gradient(ctx, 0, 0, w, 0, ...(c.rainbow ?? [c.second, c.accent, c.second]));
    ctx.beginPath();
    for (let i = 0; i < half; i++) {
      // Low notes in the middle, high ones towards the edges.
      const height = Math.max(width, band(f, i, half) * h * 0.92);
      for (const x of [w / 2 + i * step, w / 2 - (i + 1) * step]) {
        ctx.roundRect(x + (step - width) / 2, (h - height) / 2, width, height, width / 2);
      }
    }
    ctx.fill();
  };
}

function wave(): Draw {
  let phase = 0;
  return (ctx, w, h, f, c, seconds) => {
    phase += seconds * (0.6 + f.level * 2);
    const layers: [string, number, number, number][] = [
      [c.third, 0.4, -0.9, 1.9],
      [c.second, 0.6, 1.25, 0.9],
      [c.accent, 1, 1.7, 0],
    ];
    ctx.lineJoin = "round";
    ctx.lineCap = "round";
    for (const [color, alpha, scale, shift] of layers) {
      ctx.globalAlpha = alpha;
      ctx.strokeStyle = c.rainbow && alpha === 1 ? gradient(ctx, 0, 0, w, 0, ...c.rainbow) : color;
      ctx.lineWidth = Math.max(1.5, h * 0.018) * (alpha === 1 ? 1.25 : 1);
      ctx.beginPath();
      let [px, py] = [0, h / 2];
      for (let i = 0; i <= POINTS; i++) {
        const x = (i / POINTS) * w;
        const edge = Math.sin((i / POINTS) * Math.PI);
        const calm = Math.sin(i * 0.12 + phase + shift) * (0.04 + f.bass * 0.16);
        const y = h / 2 + ((f.wave[Math.min(i, POINTS - 1)] ?? 0) * scale + calm) * edge * h * 0.46;
        if (i === 0) ctx.moveTo(x, y);
        else ctx.quadraticCurveTo(px, py, (px + x) / 2, (py + y) / 2);
        [px, py] = [x, y];
      }
      ctx.stroke();
    }
    ctx.globalAlpha = 1;
  };
}

function ring(): Draw {
  let turn = 0;
  return (ctx, w, h, f, c, seconds) => {
    turn += seconds * (0.08 + f.level * 0.25);
    const size = Math.min(w, h);
    // Leaves room in the middle for a cover.
    const inner = size * 0.36 * (1 + f.bass * 0.035);
    const reach = size * 0.5 - inner;
    const count = 96;
    ctx.save();
    ctx.translate(w / 2, h / 2);
    ctx.rotate(turn);
    ctx.lineCap = "round";
    ctx.lineWidth = Math.max(1.5, size * 0.0085);
    ctx.strokeStyle = gradient(ctx, -size / 2, -size / 2, size / 2, size / 2, ...(c.rainbow ?? [c.accent, c.second, c.accent]));
    ctx.beginPath();
    for (let i = 0; i < count; i++) {
      const mirrored = i < count / 2 ? i : count - 1 - i;
      const length = Math.max(size * 0.006, band(f, mirrored, count / 2) * reach * 0.95);
      const a = (i / count) * Math.PI * 2;
      ctx.moveTo(Math.cos(a) * inner, Math.sin(a) * inner);
      ctx.lineTo(Math.cos(a) * (inner + length), Math.sin(a) * (inner + length));
    }
    ctx.stroke();
    ctx.restore();
  };
}

function particles(): Draw {
  const dots = Array.from({ length: 90 }, () => ({
    x: Math.random(), y: Math.random(), depth: 0.3 + Math.random() * 0.7, sway: Math.random() * 6.28, tone: Math.random(),
  }));
  let time = 0;
  return (ctx, w, h, f, c, seconds) => {
    time += seconds;
    const size = Math.min(w, h);
    const visible = Math.min(dots.length, Math.max(28, Math.round((w * h) / 2600)));
    for (let i = 0; i < visible; i++) {
      const d = dots[i]!;
      d.y -= seconds * d.depth * (0.025 + f.level * 0.14 + f.beat * 0.22);
      d.x += Math.sin(time * 0.5 + d.sway) * seconds * 0.012;
      if (d.y < -0.05) {
        d.y = 1.05;
        d.x = Math.random();
      }
      const energy = f.bands[Math.floor(d.tone * (BANDS - 1))]!;
      const radius = (1.2 + Math.sqrt(size) * 0.16) * d.depth * (1 + energy * 2.6);
      ctx.globalAlpha = Math.min(1, 0.25 + d.depth * 0.3 + energy * 0.6);
      ctx.fillStyle = c.rainbow ? c.rainbow[Math.floor(d.tone * c.rainbow.length)]! : d.tone < 0.4 ? c.accent : d.tone < 0.75 ? c.second : c.third;
      ctx.beginPath();
      ctx.arc(d.x * w, d.y * h, radius, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.globalAlpha = 1;
  };
}

export const DRAWINGS = { bars, mirror, wave, ring, particles };
