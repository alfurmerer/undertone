import type { ReactNode } from "react";
import { hue } from "@/themes/color";

/** The same colour for the same genre, every time. */
function place(name: string): number {
  let sum = 7;
  for (const c of name.toLowerCase()) sum = (sum * 31 + c.charCodeAt(0)) % 3600;
  return sum / 10;
}

export function GenreTile({ name, detail, onClick }: { name: string; detail?: string; onClick: () => void }) {
  const from = place(name);
  return (
    <button
      type="button"
      onClick={onClick}
      style={{ background: `linear-gradient(125deg, ${hue(from, 0.5, 0.36)}, ${hue(from + 45, 0.55, 0.22)})` }}
      className="lift relative h-22 overflow-hidden rounded-lg p-3.5 text-left text-white"
    >
      <span aria-hidden className="absolute -right-6 -bottom-8 size-24 rounded-full border-[14px] border-white/8" />
      <span className="relative line-clamp-2 leading-tight font-bold">{name}</span>
      {detail && <span className="relative mt-0.5 block text-[13px] text-white/75">{detail}</span>}
    </button>
  );
}

export const GenreGrid = ({ children }: { children: ReactNode }) => (
  <div className="grid grid-cols-[repeat(auto-fill,minmax(165px,1fr))] gap-3">{children}</div>
);
