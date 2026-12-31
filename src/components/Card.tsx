// Cards for albums, artists, playlists and online collections, and the grids
// and shelves that hold them.

import { useVirtualizer } from "@tanstack/react-virtual";
import { ChevronLeft, ChevronRight, Disc3, ListMusic, MicVocal, Play, Podcast, Sparkles } from "lucide-react";
import { type MouseEvent, type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useOffsetTop, useScroller } from "@/hooks/useScroller";
import { plural, t } from "@/i18n";
import { groupMenu, openCollection, playlistMenu } from "@/services/actions";
import { api, errorText } from "@/services/api";
import type { Album, Artist, Collection, Playlist, Tracks } from "@/services/types";
import { sourceName } from "@/stores/library";
import { go } from "@/stores/nav";
import { act, playTracks } from "@/stores/player";
import { type MenuEntry, openMenu, toast } from "@/stores/ui";
import { Cover, CoverGrid, cx, IconButton } from "./base";

interface CardProps {
  title: string;
  subtitle?: string;
  cover: ReactNode;
  round?: boolean;
  onOpen: () => void;
  onPlay?: () => void;
  menu?: () => MenuEntry[];
}

export function Card({ title, subtitle, cover, round, onOpen, onPlay, menu }: CardProps) {
  const onContextMenu = (e: MouseEvent) => {
    if (!menu) return;
    e.preventDefault();
    openMenu(e, menu());
  };
  return (
    <div className="group lift relative min-w-0" onContextMenu={onContextMenu}>
      <button type="button" onClick={onOpen} className="block w-full rounded-lg text-left">
        <span className={cx("relative block overflow-hidden shadow-lg shadow-black/20", round ? "rounded-full" : "rounded-lg")}>{cover}</span>
        <span className={cx("mt-2.5 block truncate font-semibold", round && "text-center")}>{title}</span>
        {subtitle && <span className={cx("block truncate text-[13px] text-dim", round && "text-center")}>{subtitle}</span>}
      </button>
      {onPlay && (
        <span className="pointer-events-none absolute inset-x-0 top-0 block aspect-square">
          <button
            type="button"
            aria-label={t("Play {name}", { name: title })}
            onClick={onPlay}
            className="pointer-events-auto absolute right-2.5 bottom-2.5 grid size-11 translate-y-1 place-items-center rounded-full bg-accent text-ink opacity-0 shadow-lg shadow-black/30 transition group-hover:translate-y-0 group-hover:opacity-100 focus-visible:translate-y-0 focus-visible:opacity-100 pointer-coarse:size-10 pointer-coarse:translate-y-0 pointer-coarse:opacity-90"
          >
            <Play className="size-5 translate-x-px fill-current" />
          </button>
        </span>
      )}
    </div>
  );
}

const square = "aspect-square w-full";

export function AlbumCard({ album }: { album: Album }) {
  const tracks: Tracks = { type: "query", query: { albumId: album.id, sort: "album" } };
  return (
    <Card
      title={album.title || t("Unknown album")}
      subtitle={[album.artist, album.year].filter(Boolean).join(" · ")}
      cover={<Cover art={album.art} size="m" className={square} icon={<Disc3 strokeWidth={1.25} />} />}
      onOpen={() => go({ page: "album", id: album.id })}
      onPlay={() => playTracks(tracks, 0, false)}
      menu={() => groupMenu(tracks)}
    />
  );
}

export function ArtistCard({ artist }: { artist: Artist }) {
  const tracks: Tracks = { type: "query", query: { artistId: artist.id, sort: "album" } };
  return (
    <Card
      round
      title={artist.name}
      subtitle={plural(artist.trackCount, "{n} song", "{n} songs")}
      cover={<Cover art={artist.art} size="m" className={square} icon={<MicVocal strokeWidth={1.25} />} />}
      onOpen={() => go({ page: "artist", id: artist.id })}
      onPlay={() => playTracks(tracks)}
      menu={() => groupMenu(tracks)}
    />
  );
}

export function PlaylistCard({ playlist }: { playlist: Playlist }) {
  return (
    <Card
      title={playlist.name}
      subtitle={plural(playlist.trackCount, "{n} song", "{n} songs")}
      cover={<CoverGrid covers={playlist.covers} className={square} icon={playlist.rules ? <Sparkles strokeWidth={1.25} /> : <ListMusic strokeWidth={1.25} />} />}
      onOpen={() => go({ page: "playlist", id: playlist.id })}
      onPlay={playlist.trackCount ? () => playTracks({ type: "playlist", id: playlist.id }) : undefined}
      menu={() => playlistMenu(playlist)}
    />
  );
}

async function playCollection(c: Collection): Promise<void> {
  try {
    const { tracks } = await api.openCollection(c);
    act(api.play({ type: "list", tracks }));
  } catch (e) {
    toast(errorText(e), "error");
  }
}

const KIND_ICON = { album: Disc3, artist: MicVocal, playlist: ListMusic, podcast: Podcast };

export function CollectionCard({ item, showSource }: { item: Collection; showSource?: boolean }) {
  const Icon = KIND_ICON[item.kind];
  const source = showSource && item.provider !== "local" ? sourceName(item.provider) : null;
  return (
    <Card
      round={item.kind === "artist"}
      title={item.title}
      subtitle={[item.subtitle, item.year, source].filter(Boolean).join(" · ")}
      cover={<Cover art={item.art} size="m" className={square} icon={<Icon strokeWidth={1.25} />} />}
      onOpen={() => openCollection(item)}
      onPlay={item.provider === "local" ? undefined : () => void playCollection(item)}
    />
  );
}

/** Smallest card, by density. The grid fits as many as it can. */
const MIN_CARD = 150;
const CAPTION = 62;

/** A grid of any length of which only the visible rows exist. */
export function CardGrid<T>({ total, item, need, render, gap = 20 }: {
  total: number;
  item: (index: number) => T | undefined;
  need?: (from: number, to: number) => void;
  render: (value: T) => ReactNode;
  gap?: number;
}) {
  const box = useRef<HTMLDivElement>(null);
  const scroller = useScroller();
  const offset = useOffsetTop(box);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const element = box.current!;
    const watcher = new ResizeObserver(() => setWidth(element.clientWidth));
    setWidth(element.clientWidth);
    watcher.observe(element);
    return () => watcher.disconnect();
  }, []);
  const columns = Math.max(2, Math.floor((width + gap) / (MIN_CARD + gap)));
  const card = (width - gap * (columns - 1)) / columns;
  const height = card + CAPTION + gap;
  const rows = useVirtualizer({
    count: width ? Math.ceil(total / columns) : 0,
    getScrollElement: () => scroller.current,
    estimateSize: () => height,
    scrollMargin: offset,
    overscan: 2,
  });
  useEffect(() => rows.measure(), [height, rows]);
  const visible = rows.getVirtualItems();
  const [from, to] = [(visible[0]?.index ?? 0) * columns, ((visible.at(-1)?.index ?? 0) + 1) * columns - 1];
  useEffect(() => need?.(from, Math.min(to, Math.max(0, total - 1))), [need, from, to, total]);

  return (
    <div ref={box} className="relative" style={{ height: rows.getTotalSize() }}>
      {visible.map((row) => (
        <div
          key={row.key}
          className="absolute inset-x-0 top-0 grid"
          style={{ gap, gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`, transform: `translateY(${row.start - offset}px)` }}
        >
          {Array.from({ length: Math.min(columns, total - row.index * columns) }, (_, i) => {
            const index = row.index * columns + i;
            const value = item(index);
            return value === undefined ? <div key={index} className="skeleton aspect-square" /> : <div key={index} className="min-w-0">{render(value)}</div>;
          })}
        </div>
      ))}
    </div>
  );
}

/** One row of cards that scrolls sideways. */
export function Shelf({ title, children, action }: { title: string; children: ReactNode; action?: ReactNode }) {
  const row = useRef<HTMLDivElement>(null);
  const [edges, setEdges] = useState({ left: false, right: false });
  const measure = () => {
    const e = row.current;
    if (e) setEdges({ left: e.scrollLeft > 4, right: e.scrollLeft + e.clientWidth < e.scrollWidth - 4 });
  };
  useEffect(() => {
    measure();
    const watcher = new ResizeObserver(measure);
    watcher.observe(row.current!);
    return () => watcher.disconnect();
  }, [children]);
  const scroll = (direction: number) =>
    row.current?.scrollBy({ left: direction * row.current.clientWidth * 0.85, behavior: "smooth" });
  return (
    <section className="mb-9">
      <header className="mb-3 flex min-h-9 items-center gap-1">
        <h2 className="mr-auto text-xl font-bold">{title}</h2>
        {action}
        {(edges.left || edges.right) && (
          <>
            <IconButton size={32} label={t("Scroll left")} disabled={!edges.left} className="pointer-coarse:hidden" onClick={() => scroll(-1)}><ChevronLeft className="size-5" /></IconButton>
            <IconButton size={32} label={t("Scroll right")} disabled={!edges.right} className="pointer-coarse:hidden" onClick={() => scroll(1)}><ChevronRight className="size-5" /></IconButton>
          </>
        )}
      </header>
      <div
        ref={row}
        onScroll={measure}
        className="-mx-2 -mt-1 grid auto-cols-[minmax(150px,17%)] grid-flow-col gap-5 overflow-x-auto overscroll-x-contain px-2 max-[699px]:auto-cols-[42%] max-[699px]:gap-3.5 pt-1 pb-2 [scrollbar-width:none]"
      >
        {children}
      </div>
    </section>
  );
}
