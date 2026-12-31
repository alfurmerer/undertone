// A bar chart of one measure, with a value under the pointer.

import { cx } from "./base";

export interface Bar {
  /** Under the bar, when there is room for it. */
  label?: string;
  /** Spoken and shown with the value. */
  name: string;
  value: number;
}

export function Bars({ bars, format, label, height = 160 }: { bars: Bar[]; format: (value: number) => string; label: string; height?: number }) {
  const most = Math.max(...bars.map((b) => b.value), 1);
  const labelled = bars.some((b) => b.label);
  return (
    <div role="group" aria-label={label}>
      <div className="relative flex items-end gap-0.5 border-b border-line" style={{ height }}>
        <span aria-hidden className="pointer-events-none absolute inset-x-0 top-0 border-t border-line/60" />
        <span aria-hidden className="pointer-events-none absolute top-1 left-0 text-[11px] text-faint tabular-nums">{format(most === 1 ? 0 : most)}</span>
        {bars.map((b, i) => (
          <span key={i} role="img" aria-label={`${b.name}: ${format(b.value)}`} className="group/bar relative flex h-full flex-1 items-end justify-center">
            <span
              className={cx("w-full max-w-6 rounded-t-[4px] transition-[filter,opacity] group-hover/bar:opacity-100", b.value ? "bg-accent opacity-80" : "bg-line")}
              style={{ height: b.value ? `max(3px, ${(b.value / most) * 86}%)` : 1 }}
            />
            <span aria-hidden className={cx("pointer-events-none absolute z-10 rounded-md bg-text px-2.5 py-1 text-[12px] font-semibold whitespace-nowrap text-(--base) opacity-0 transition-opacity group-hover/bar:opacity-100", i < bars.length / 4 ? "left-0" : i >= (bars.length * 3) / 4 ? "right-0" : "left-1/2 -translate-x-1/2")} style={{ bottom: `calc(${(b.value / most) * 86}% + 6px)` }}>
              {b.name} · {format(b.value)}
            </span>
          </span>
        ))}
      </div>
      {labelled && (
        <div aria-hidden className="mt-1.5 flex gap-0.5 text-[11px] text-faint">
          {bars.map((b, i) => <span key={i} className="flex min-w-0 flex-1 justify-center whitespace-nowrap">{b.label && <span>{b.label}</span>}</span>)}
        </div>
      )}
    </div>
  );
}

/** Names with a bar behind each, longest first. */
export function Ranking({ items, format, onOpen }: { items: [string, number][]; format: (value: number) => string; onOpen?: (name: string) => void }) {
  const most = Math.max(...items.map(([, n]) => n), 1);
  return (
    <ol className="space-y-3">
      {items.map(([name, n]) => (
        <li key={name}>
          <div className="mb-1 flex justify-between gap-4">
            {onOpen ? <button type="button" onClick={() => onOpen(name)} className="truncate text-left font-medium hover:underline">{name}</button> : <span className="truncate font-medium">{name}</span>}
            <span className="shrink-0 text-dim tabular-nums">{format(n)}</span>
          </div>
          <div className="h-1.5 rounded-full bg-line"><div className="h-full rounded-full bg-accent opacity-80" style={{ width: `${(n / most) * 100}%` }} /></div>
        </li>
      ))}
    </ol>
  );
}
