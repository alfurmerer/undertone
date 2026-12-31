// Headers shared by the pages.

import { ListStart, Play, Shuffle } from "lucide-react";
import { type ReactNode, useEffect, useRef } from "react";
import { t } from "@/i18n";
import { enqueue } from "@/services/actions";
import type { Tracks } from "@/services/types";
import { playTracks } from "@/stores/player";
import { Button, cx, IconButton } from "./base";

export function PageTitle({ children, actions }: { children: ReactNode; actions?: ReactNode }) {
  return (
    <header className="mb-5 flex min-h-11 flex-wrap items-center justify-between gap-x-4 gap-y-2">
      <h1 className="text-[28px] leading-tight font-bold tracking-tight">{children}</h1>
      {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
    </header>
  );
}

export function Tabs<T extends string>({ tabs, value, onChange, children }: { tabs: { id: T; name: string }[]; value: T; onChange: (id: T) => void; children?: ReactNode }) {
  const list = useRef<HTMLDivElement>(null);
  // On a phone the row of tabs scrolls sideways.
  useEffect(() => {
    list.current?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest", inline: "center" });
  }, [value]);
  return (
    <div className="mb-5 flex flex-wrap items-center gap-x-1 gap-y-3 border-b border-line">
      <div ref={list} role="tablist" className="flex flex-wrap max-[699px]:-mx-4 max-[699px]:w-screen max-[699px]:flex-nowrap max-[699px]:overflow-x-auto max-[699px]:px-4 max-[699px]:[scrollbar-width:none] max-[699px]:[&>*]:shrink-0">
        {tabs.map((tab) => (
          <button
            key={tab.id}
            type="button"
            role="tab"
            aria-selected={tab.id === value}
            onClick={() => onChange(tab.id)}
            className={cx("-mb-px h-10 border-b-2 px-3.5 font-semibold transition-colors", tab.id === value ? "border-accent text-text" : "border-transparent text-dim hover:text-text")}
          >
            {tab.name}
          </button>
        ))}
      </div>
      {children && <div className="ml-auto flex flex-wrap items-center gap-2 pb-2 max-[699px]:ml-0 max-[699px]:w-full max-[699px]:[&>*]:min-w-0 max-[699px]:[&>.field]:flex-1">{children}</div>}
    </div>
  );
}

/** The large header of an album, artist, playlist or online collection. */
export function Hero({ cover, title, facts, text, children }: { cover: ReactNode; title: string; facts: ReactNode; text?: string; children: ReactNode }) {
  return (
    <header className="mb-7 flex flex-wrap items-end gap-x-7 gap-y-5 max-[699px]:justify-center max-[699px]:gap-y-4 max-[699px]:pt-2 max-[699px]:text-center max-[699px]:[&_.flex]:justify-center">
      <div className="w-[clamp(140px,20vw,224px)] shrink-0 max-[699px]:w-[min(56vw,240px)] overflow-hidden rounded-xl shadow-2xl shadow-black/30 [&>*]:aspect-square [&>*]:w-full">{cover}</div>
      <div className="min-w-64 flex-1">
        <h1 className="selectable line-clamp-3 text-[clamp(1.7rem,3.4vw,3rem)] leading-[1.08] font-bold tracking-tight text-balance">{title}</h1>
        <div className="mt-2 text-dim">{facts}</div>
        {text && <p className="selectable mt-2 line-clamp-3 max-w-prose text-dim">{text}</p>}
        <div className="mt-5 flex flex-wrap items-center gap-2">{children}</div>
      </div>
    </header>
  );
}

export function PlayButtons({ tracks, disabled }: { tracks: Tracks; disabled?: boolean }) {
  return (
    <>
      <Button look="solid" disabled={disabled} icon={<Play className="size-4 fill-current" />} onClick={() => playTracks(tracks, 0, false)}>{t("Play")}</Button>
      <Button disabled={disabled} icon={<Shuffle className="size-4" />} onClick={() => playTracks(tracks, 0, true)}>{t("Shuffle")}</Button>
      <IconButton label={t("Play next")} disabled={disabled} onClick={() => enqueue(tracks, true)}><ListStart className="size-4.5" /></IconButton>
    </>
  );
}

/** Joins the parts of a line that exist with a middle dot. */
export const joined = (...parts: (string | number | null | undefined | false)[]) => parts.filter(Boolean).join(" · ");
