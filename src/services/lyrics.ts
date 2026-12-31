// Reads plain and time-stamped (LRC) lyrics.

export interface LyricLine {
  /** Null when the lyrics have no timing. */
  secs: number | null;
  text: string;
}

const STAMP = /\[(\d{1,3}):(\d{1,2}(?:[.:]\d{1,3})?)\]/g;

export function parseLyrics(source: string): LyricLine[] {
  const offset = Number(/\[offset:\s*([+-]?\d+)\]/i.exec(source)?.[1] ?? 0) / 1000;
  const timed: LyricLine[] = [];
  const plain: LyricLine[] = [];
  for (const raw of source.split(/\r?\n/)) {
    const stamps = [...raw.matchAll(STAMP)];
    const text = raw.replace(STAMP, "").replace(/<\d+:\d+(?:\.\d+)?>/g, "").trim();
    // Lines such as [ar:Name] describe the file.
    if (!stamps.length && /^\[[a-z#]+:.*\]$/i.test(raw.trim())) continue;
    plain.push({ secs: null, text });
    // A chorus can carry several times on one line.
    for (const [, m, s] of stamps) {
      timed.push({ secs: Math.max(0, Number(m) * 60 + Number(s!.replace(":", ".")) - offset), text });
    }
  }
  if (timed.length) return timed.sort((a, b) => a.secs! - b.secs!);
  while (plain.length && !plain[0]!.text) plain.shift();
  while (plain.length && !plain.at(-1)!.text) plain.pop();
  return plain;
}

/** Index of the line being sung, or -1 before the first. */
export function currentLine(lines: LyricLine[], secs: number): number {
  let [low, high] = [0, lines.length];
  while (low < high) {
    const middle = (low + high) >> 1;
    if ((lines[middle]!.secs ?? Infinity) <= secs) low = middle + 1;
    else high = middle;
  }
  return low - 1;
}
