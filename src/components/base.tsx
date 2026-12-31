// The small parts every page is made of.

import { LoaderCircle, Music2 } from "lucide-react";
import { type ComponentProps, type CSSProperties, type ReactNode, useEffect, useState } from "react";
import { coverUrl } from "@/services/format";

export const cx = (...parts: (string | false | null | undefined)[]) => parts.filter(Boolean).join(" ");

type ButtonProps = ComponentProps<"button"> & { look?: "solid" | "soft" | "ghost" | "danger"; icon?: ReactNode };

export function Button({ look = "soft", icon, className, children, ...rest }: ButtonProps) {
  return (
    <button
      type="button"
      className={cx(
        "inline-flex h-9 shrink-0 items-center justify-center gap-2 rounded-full px-4 font-semibold whitespace-nowrap transition-colors disabled:opacity-45",
        look === "solid" && "bg-accent text-ink hover:brightness-110",
        look === "soft" && "bg-raised hover:bg-hover",
        look === "ghost" && "text-dim hover:bg-hover hover:text-text",
        look === "danger" && "bg-raised text-danger hover:bg-hover",
        className,
      )}
      {...rest}
    >
      {icon}
      {children}
    </button>
  );
}

type IconButtonProps = ComponentProps<"button"> & { label: string; active?: boolean; size?: number };

/** A round button with only an icon. `label` is its tooltip and its name. */
export function IconButton({ label, active, size = 36, className, style, ...rest }: IconButtonProps) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      aria-pressed={active}
      style={{ width: size, height: size, ...style }}
      className={cx(
        "relative grid shrink-0 place-items-center rounded-full transition-colors hover:bg-hover disabled:opacity-35 disabled:hover:bg-transparent",
        active ? "text-accent" : "text-dim hover:text-text",
        className,
      )}
      {...rest}
    />
  );
}

interface RangeProps {
  value: number;
  min?: number;
  max?: number;
  step?: number;
  label: string;
  onChange: (value: number) => void;
  /** Called once when the user lets go. */
  onCommit?: (value: number) => void;
  quiet?: boolean;
  vertical?: boolean;
  disabled?: boolean;
  className?: string;
  text?: string;
}

export function Range({ value, min = 0, max = 100, step = 1, label, onChange, onCommit, quiet, vertical, disabled, className, text }: RangeProps) {
  const fill = max > min ? ((value - min) / (max - min)) * 100 : 0;
  return (
    <input
      type="range"
      aria-label={label}
      aria-valuetext={text}
      disabled={disabled}
      value={value}
      min={min}
      max={max}
      step={step}
      onChange={(e) => onChange(Number(e.target.value))}
      onPointerUp={(e) => onCommit?.(Number(e.currentTarget.value))}
      onKeyUp={(e) => e.key.startsWith("Arrow") && onCommit?.(Number(e.currentTarget.value))}
      className={cx("range", quiet && "quiet", vertical && "vertical", className)}
      style={{ "--fill": `${fill}%` } as CSSProperties}
    />
  );
}

export function Switch({ on, onChange, label, disabled }: { on: boolean; onChange: (on: boolean) => void; label: string; disabled?: boolean }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!on)}
      className={cx("h-6 w-10.5 shrink-0 rounded-full p-0.5 transition-colors disabled:opacity-40", on ? "bg-accent" : "bg-line")}
    >
      <span className={cx("block size-5 rounded-full transition-transform", on ? "translate-x-4.5 bg-ink" : "bg-text/85")} />
    </button>
  );
}

export interface Choice<T extends string> {
  id: T;
  name: string;
  icon?: ReactNode;
}

export function Segmented<T extends string>({ value, choices, onChange, label }: { value: T; choices: Choice<T>[]; onChange: (id: T) => void; label: string }) {
  return (
    <div role="radiogroup" aria-label={label} className="inline-flex flex-wrap gap-0.5 rounded-md bg-raised p-0.75">
      {choices.map((c) => (
        <button
          key={c.id}
          type="button"
          role="radio"
          aria-checked={c.id === value}
          onClick={() => onChange(c.id)}
          className={cx(
            "flex h-7.5 items-center gap-1.5 rounded-sm px-3 font-medium transition-colors",
            c.id === value ? "bg-accent text-ink" : "text-dim hover:text-text",
          )}
        >
          {c.icon}
          {c.name}
        </button>
      ))}
    </div>
  );
}

export function Select<T extends string>({ value, choices, onChange, label, className }: { value: T; choices: Choice<T>[]; onChange: (id: T) => void; label: string; className?: string }) {
  return (
    <select aria-label={label} value={value} onChange={(e) => onChange(e.target.value as T)} className={cx("field max-w-full", className)}>
      {choices.map((c) => (
        <option key={c.id} value={c.id}>
          {c.name}
        </option>
      ))}
    </select>
  );
}

/** Artwork, or a quiet stand-in while there is none. */
export function Cover({ art, size, className, alt = "", icon }: { art: string | null; size: "s" | "m" | "l"; className?: string; alt?: string; icon?: ReactNode }) {
  const url = coverUrl(art, size);
  const [failed, setFailed] = useState<string | null>(null);
  return (
    <div className={cx("cover grid shrink-0 place-items-center overflow-hidden bg-raised", className)}>
      {url && failed !== url ? (
        <img src={url} alt={alt} loading="lazy" decoding="async" draggable={false} onError={() => setFailed(url)} className="size-full object-cover" />
      ) : (
        <span className="text-faint [&>svg]:size-[38%] [&>svg]:min-h-4 [&>svg]:min-w-4 grid size-full place-items-center">{icon ?? <Music2 strokeWidth={1.5} />}</span>
      )}
    </div>
  );
}

/** Up to four covers in a square, for playlists. */
export function CoverGrid({ covers, className, icon }: { covers: string[]; className?: string; icon?: ReactNode }) {
  if (covers.length < 4) return <Cover art={covers[0] ?? null} size="m" className={className} icon={icon} />;
  return (
    <div className={cx("grid shrink-0 grid-cols-2 overflow-hidden", className)}>
      {covers.slice(0, 4).map((art) => (
        <Cover key={art} art={art} size="s" className="aspect-square" />
      ))}
    </div>
  );
}

export function Badge({ children, strong, title }: { children: ReactNode; strong?: boolean; title?: string }) {
  return (
    <span
      title={title}
      className={cx(
        "inline-flex h-5 shrink-0 items-center rounded-full border px-2 text-[11px] font-semibold whitespace-nowrap",
        strong ? "border-accent/45 text-accent" : "border-line text-dim",
      )}
    >
      {children}
    </span>
  );
}

export function Empty({ icon, title, text, children }: { icon?: ReactNode; title: string; text?: string; children?: ReactNode }) {
  return (
    <div className="mx-auto flex max-w-md flex-col items-center gap-3 px-6 py-16 text-center">
      {icon && <span className="mb-1 text-faint [&>svg]:size-9">{icon}</span>}
      <h2 className="text-lg font-semibold text-balance">{title}</h2>
      {text && <p className="text-dim text-pretty">{text}</p>}
      {children && <div className="mt-2 flex flex-wrap justify-center gap-2">{children}</div>}
    </div>
  );
}

/** Appears only when waiting takes long enough to notice. */
export function Loading({ label }: { label: string }) {
  const [show, setShow] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setShow(true), 250);
    return () => clearTimeout(timer);
  }, []);
  return show ? (
    <div role="status" className="flex items-center justify-center gap-2.5 py-14 text-dim">
      <LoaderCircle className="size-4 animate-spin" />
      {label}
    </div>
  ) : null;
}

export function PlayingBars({ paused }: { paused?: boolean }) {
  return (
    <span aria-hidden className={cx("playing-bars flex h-3.5 items-end gap-0.5", paused && "is-paused")}>
      <i />
      <i />
      <i />
    </span>
  );
}
