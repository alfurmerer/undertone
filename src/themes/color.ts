// Small colour helpers. Colours are `#rrggbb` throughout.

type Rgb = [number, number, number];

export function parse(hex: string): Rgb {
  const n = parseInt(/^#[0-9a-f]{6}$/i.test(hex) ? hex.slice(1) : "74d8c4", 16);
  return [n >> 16, (n >> 8) & 255, n & 255];
}

export function format([r, g, b]: Rgb): string {
  const part = (v: number) => Math.round(Math.min(255, Math.max(0, v))).toString(16).padStart(2, "0");
  return `#${part(r)}${part(g)}${part(b)}`;
}

export function mix(a: string, b: string, amount: number): string {
  const [x, y] = [parse(a), parse(b)];
  return format(x.map((v, i) => v + (y[i]! - v) * amount) as Rgb);
}

function luminance(hex: string): number {
  const [r, g, b] = parse(hex).map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  }) as Rgb;
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG contrast ratio, from 1 to 21. */
export function contrast(a: string, b: string): number {
  const [x, y] = [luminance(a), luminance(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

/** Lightens or darkens a colour until it can be read on `background`. */
export function readable(color: string, background: string, ratio: number): string {
  const towards = luminance(background) > 0.35 ? "#000000" : "#ffffff";
  let result = format(parse(color));
  for (let step = 1; step <= 20 && contrast(result, background) < ratio; step++) {
    result = mix(color, towards, step / 20);
  }
  return result;
}

/** Black or white, whichever is clearer on `color`. */
export function inkOn(color: string): string {
  return contrast(color, "#0b1013") >= contrast(color, "#ffffff") ? "#0b1013" : "#ffffff";
}

export function toUnit(hex: string): Rgb {
  return parse(hex).map((v) => v / 255) as Rgb;
}

/** A colour from its place on the colour wheel, 0 to 360. */
export function hue(degrees: number, saturation = 0.85, lightness = 0.72): string {
  const reach = saturation * Math.min(lightness, 1 - lightness);
  const part = (n: number) => {
    const k = (((n + degrees / 30) % 12) + 12) % 12;
    return 255 * (lightness - reach * Math.max(-1, Math.min(k - 3, 9 - k, 1)));
  };
  return format([part(0), part(8), part(4)]);
}

/** Colours all around the wheel, ending where they began. */
export const spectrum = (from = 0, count = 7) => Array.from({ length: count + 1 }, (_, i) => hue(from + (i / count) * 360));
