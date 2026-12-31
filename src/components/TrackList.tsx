// The song list. Only rows on screen exist, so its cost does not depend on
// how many songs there are.

import { useVirtualizer } from "@tanstack/react-virtual";
import { Download, Ellipsis, ExternalLink, GripVertical, Heart, Play } from "lucide-react";
import { type KeyboardEvent, memo, type MouseEvent, type PointerEvent, useCallback, useEffect, useRef, useState } from "react";
import { isTouch } from "@/hooks/usePhone";
import { useOffsetTop, useScroller } from "@/hooks/useScroller";
import { t, useLanguage } from "@/i18n";
import { isPlayable, playRow, sameTrack, toggleFavorite, trackMenu } from "@/services/actions";
import { duration, isLossless, quality } from "@/services/format";
import type { Track, Tracks } from "@/services/types";
import { sourceName } from "@/stores/library";
import { go } from "@/stores/nav";
import { usePlayer } from "@/stores/player";
import { openDialog, openMenu } from "@/stores/ui";
import { useSettings } from "@/stores/settings";
import { Badge, Cover, cx, IconButton, PlayingBars } from "./base";

const ROW = { compact: 42, cozy: 52, spacious: 62 };

interface Props {
  total: number;
  item: (index: number) => Track | undefined;
  /** Asks for rows that are about to be shown. */
  need?: (from: number, to: number) => void;
  /** What pressing play on a row plays. */
  tracks: Tracks;
  /** A song is followed by similar ones, not by the next row. */
  similar?: boolean;
  /** "track" shows album positions, "index" counts, "none" shows covers only. */
  numbers?: "track" | "index" | "none";
  hideAlbum?: boolean;
  hideArt?: boolean;
  showSource?: boolean;
  detail?: (track: Track) => string;
  onReorder?: (from: number, to: number) => void;
  onRemove?: (indexes: number[]) => void;
}

export function TrackList(props: Props) {
  const { total, item, need, tracks, similar, onReorder, onRemove } = props;
  useLanguage();
  const density = useSettings((s) => s.appearance.density);
  // Fingers need more room than a pointer.
  const rowHeight = Math.max(ROW[density], isTouch() ? 58 : 0);
  const box = useRef<HTMLDivElement>(null);
  const scroller = useScroller();
  const offset = useOffsetTop(box);
  const [selected, setSelected] = useState<ReadonlySet<number>>(new Set());
  const [focus, setFocus] = useState(0);
  const anchor = useRef(0);
  const [drag, setDrag] = useState<{ from: number; to: number } | null>(null);

  const list = useVirtualizer({
    count: total,
    getScrollElement: () => scroller.current,
    estimateSize: () => rowHeight,
    scrollMargin: offset,
    overscan: 8,
  });
  const rows = list.getVirtualItems();
  const [from, to] = [rows[0]?.index ?? 0, rows.at(-1)?.index ?? 0];
  useEffect(() => need?.(from, to), [need, from, to]);
  useEffect(() => list.measure(), [rowHeight, list]);
  useEffect(() => {
    // Another list means the old choice points at different songs.
    setSelected(new Set());
    setFocus(0);
  }, [total]);

  const select = useCallback((index: number, e: { ctrlKey: boolean; shiftKey: boolean }) => {
    setFocus(index);
    if (e.shiftKey) {
      const [a, b] = [Math.min(anchor.current, index), Math.max(anchor.current, index)];
      setSelected(new Set(Array.from({ length: b - a + 1 }, (_, i) => a + i)));
      return;
    }
    anchor.current = index;
    setSelected((old) => {
      if (!e.ctrlKey) return new Set([index]);
      const next = new Set(old);
      if (!next.delete(index)) next.add(index);
      return next;
    });
  }, []);

  const menu = useCallback(
    (index: number, at: { clientX: number; clientY: number }) => {
      setFocus(index);
      const chosen = selected.has(index) ? [...selected].sort((a, b) => a - b) : [index];
      if (!selected.has(index)) {
        setSelected(new Set([index]));
        anchor.current = index;
      }
      const found = chosen.map(item).filter((x) => x !== undefined);
      openMenu(at, trackMenu(found, { tracks, index, similar, remove: onRemove && (() => onRemove(chosen)) }));
    },
    [selected, item, tracks, similar, onRemove],
  );

  const onKeyDown = (e: KeyboardEvent) => {
    const move = { ArrowDown: 1, ArrowUp: -1, PageDown: 10, PageUp: -10, Home: -total, End: total }[e.key];
    if (move !== undefined) {
      e.preventDefault();
      const next = Math.min(total - 1, Math.max(0, focus + move));
      select(next, { ctrlKey: false, shiftKey: e.shiftKey });
      list.scrollToIndex(next);
    } else if (e.key === "Enter") {
      const track = item(focus);
      if (track) playRow(track, tracks, focus, similar);
    } else if (e.key === "Delete" && onRemove && selected.size) {
      onRemove([...selected]);
    } else if (e.key === "a" && e.ctrlKey) {
      e.preventDefault();
      setSelected(new Set(Array.from({ length: Math.min(total, 5000) }, (_, i) => i)));
    } else if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) {
      e.preventDefault();
      const row = box.current?.querySelector(`[data-row="${focus}"]`)?.getBoundingClientRect();
      if (row) menu(focus, { clientX: row.left + 60, clientY: row.top + row.height / 2 });
    }
  };

  const startDrag = (index: number) => (e: PointerEvent<HTMLElement>) => {
    if (!onReorder || e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const parent = scroller.current!;
    let target = index;
    let pointer = e.clientY;
    const update = () => {
      const top = box.current!.getBoundingClientRect().top;
      target = Math.min(total - 1, Math.max(0, Math.floor((pointer - top) / rowHeight)));
      setDrag({ from: index, to: target });
    };
    const move = (e: globalThis.PointerEvent) => {
      pointer = e.clientY;
      update();
    };
    // Holding a row near the edge scrolls, for long playlists.
    const scroll = setInterval(() => {
      const view = parent.getBoundingClientRect();
      const speed = pointer < view.top + 60 ? -14 : pointer > view.bottom - 150 ? 14 : 0;
      if (speed) {
        parent.scrollTop += speed;
        update();
      }
    }, 16);
    const stop = (commit: boolean) => {
      clearInterval(scroll);
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", drop);
      window.removeEventListener("pointercancel", drop);
      window.removeEventListener("keydown", cancel);
      setDrag(null);
      if (commit && target !== index) onReorder(index, target);
    };
    const drop = (e: globalThis.PointerEvent) => stop(e.type === "pointerup");
    const cancel = (e: globalThis.KeyboardEvent) => e.key === "Escape" && stop(false);
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", drop);
    window.addEventListener("pointercancel", drop);
    window.addEventListener("keydown", cancel);
    update();
  };

  return (
    <div
      ref={box}
      role="grid"
      aria-rowcount={total}
      aria-label={t("Songs")}
      tabIndex={0}
      onKeyDown={onKeyDown}
      className="@container relative rounded-lg outline-offset-4"
      style={{ height: list.getTotalSize() }}
    >
      {rows.map((row) => (
        <Row
          key={row.key}
          index={row.index}
          top={row.start - offset}
          height={rowHeight}
          track={item(row.index)}
          selected={selected.has(row.index)}
          focused={focus === row.index}
          dragged={drag?.from === row.index}
          props={props}
          onSelect={select}
          onMenu={menu}
          onGrip={onReorder ? startDrag(row.index) : undefined}
        />
      ))}
      {drag && drag.from !== drag.to && (
        <div
          className="pointer-events-none absolute inset-x-2 h-0.5 rounded-full bg-accent"
          style={{ top: (drag.to > drag.from ? drag.to + 1 : drag.to) * rowHeight - 1 }}
        />
      )}
    </div>
  );
}

interface RowProps {
  index: number;
  top: number;
  height: number;
  track: Track | undefined;
  selected: boolean;
  focused: boolean;
  dragged: boolean;
  props: Props;
  onSelect: (index: number, e: { ctrlKey: boolean; shiftKey: boolean }) => void;
  onMenu: (index: number, at: { clientX: number; clientY: number }) => void;
  onGrip?: (e: PointerEvent<HTMLElement>) => void;
}

const Row = memo(function Row({ index, top, height, track, selected, focused, dragged, props, onSelect, onMenu, onGrip }: RowProps) {
  const current = usePlayer((s) => !!track && sameTrack(s.track, track));
  const paused = usePlayer((s) => current && !s.moving);
  const style = { height, transform: `translateY(${top}px)` };
  if (!track) {
    return (
      <div className="absolute inset-x-0 top-0 flex items-center gap-3 px-3" style={style}>
        <div className="skeleton size-9" />
        <div className="skeleton h-3.5 w-1/3" />
      </div>
    );
  }
  const { numbers = "none", hideAlbum, hideArt, showSource, detail, tracks, similar } = props;
  const number = numbers === "track" ? (track.trackNo ?? "") : index + 1;
  const play = () => playRow(track, tracks, index, similar);
  const stop = (run: () => void) => (e: MouseEvent) => {
    e.stopPropagation();
    run();
  };
  const playable = isPlayable(track);
  return (
    <div
      role="row"
      data-row={index}
      aria-rowindex={index + 1}
      aria-selected={selected}
      onClick={(e) => (isTouch() ? play() : onSelect(index, e))}
      onDoubleClick={() => isTouch() || play()}
      onContextMenu={(e) => {
        e.preventDefault();
        onMenu(index, e);
      }}
      style={style}
      className={cx(
        "group absolute inset-x-0 top-0 flex items-center gap-3 rounded-md px-3 max-[699px]:px-1.5",
        selected ? "bg-hover" : "hover:bg-raised",
        focused && selected && "ring-1 ring-line ring-inset",
        dragged && "opacity-45",
        !playable && "text-dim",
      )}
    >
      {onGrip && (
        <span onPointerDown={onGrip} title={t("Drag to reorder")} onClick={(e) => e.stopPropagation()} className="-ml-2 grid h-full w-4 cursor-grab touch-none place-items-center text-faint opacity-0 group-hover:opacity-100 pointer-coarse:w-7 pointer-coarse:opacity-100">
          <GripVertical className="size-4" />
        </span>
      )}
      {numbers !== "none" && (
        <span className="relative grid w-7 shrink-0 place-items-center text-faint tabular-nums">
          <span className={cx("group-hover:opacity-0", current && "opacity-0")}>{number}</span>
          {current && <span className="absolute group-hover:opacity-0"><PlayingBars paused={paused} /></span>}
          <PlayGlyph track={track} onClick={stop(play)} />
        </span>
      )}
      {!hideArt && (
        <span className="relative">
          <Cover art={track.art} size="s" className={cx("rounded-sm", height < 48 ? "size-7.5" : height < 58 ? "size-10" : "size-12")} />
          {numbers === "none" && (
            <span className={cx("absolute inset-0 grid place-items-center rounded-sm bg-black/55 text-white transition-opacity group-hover:opacity-100", !current && "opacity-0")}>
              {current && <span className="absolute group-hover:opacity-0"><PlayingBars paused={paused} /></span>}
              <PlayGlyph track={track} onClick={stop(play)} />
            </span>
          )}
        </span>
      )}
      <span className="min-w-0 flex-[3]">
        <span className={cx("block truncate font-medium", current && "text-accent")}>{track.title}</span>
        <span className="block truncate text-[13px] text-dim">{track.artist || t("Unknown artist")}</span>
      </span>
      {!hideAlbum && (
        <span className="hidden min-w-0 flex-[2] truncate text-dim @2xl:block">
          {track.albumId && track.provider === "local" ? (
            <button type="button" className="max-w-full truncate hover:text-text hover:underline" onClick={stop(() => go({ page: "album", id: track.albumId! }))}>
              {track.album}
            </button>
          ) : (
            track.album
          )}
        </span>
      )}
      {detail && <span className="hidden w-28 shrink-0 truncate text-right text-[13px] text-dim @3xl:block">{detail(track)}</span>}
      <span className="hidden shrink-0 items-center justify-end gap-1.5 @lg:flex">
        <AvailabilityBadge track={track} />
        {track.codec && track.availability !== "external" && (
          <Badge strong={isLossless(track.codec)} title={isLossless(track.codec) ? t("Lossless") : t("Lossy")}>
            {quality(track)}
          </Badge>
        )}
        {showSource && <Badge>{sourceName(track.provider)}</Badge>}
      </span>
      <span className="flex shrink-0 items-center">
        {track.downloadable && (
          <IconButton size={30} label={t("Download…")} onClick={stop(() => openDialog({ type: "download", track }))}>
            <Download className="size-4" />
          </IconButton>
        )}
        <IconButton
          size={30}
          label={track.favorite ? t("Remove from favorites") : t("Add to favorites")}
          active={track.favorite}
          className={cx(!track.favorite && "opacity-0 group-hover:opacity-100 focus-visible:opacity-100 pointer-coarse:hidden")}
          onClick={stop(() => toggleFavorite(track))}
        >
          <Heart className={cx("size-4", track.favorite && "fill-current")} />
        </IconButton>
      </span>
      <span className="hidden w-12 shrink-0 text-right @xs:block text-[13px] text-dim tabular-nums">{duration(track.durationMs)}</span>
      <IconButton
        size={30}
        label={t("More")}
        className="opacity-0 group-hover:opacity-100 focus-visible:opacity-100 pointer-coarse:-mr-2 pointer-coarse:size-10! pointer-coarse:opacity-100"
        onClick={(e) => {
          e.stopPropagation();
          onMenu(index, e);
        }}
      >
        <Ellipsis className="size-4" />
      </IconButton>
    </div>
  );
});

function PlayGlyph({ track, onClick }: { track: Track; onClick: (e: MouseEvent) => void }) {
  const playable = isPlayable(track);
  return (
    <button
      type="button"
      tabIndex={-1}
      aria-label={playable ? t("Play") : t("Open its web page")}
      onClick={onClick}
      className="absolute inset-0 grid place-items-center opacity-0 group-hover:opacity-100"
    >
      {playable ? <Play className="size-4 fill-current" /> : <ExternalLink className="size-4" />}
    </button>
  );
}

/** Says when a result is not simply the full song. */
export function AvailabilityBadge({ track }: { track: Track }) {
  if (track.availability === "preview") return <Badge title={t("The source only offers a short excerpt.")}>{t("Preview")}</Badge>;
  if (track.availability === "live") return <Badge>{t("Live")}</Badge>;
  if (track.availability === "embedded") return <Badge title={t("Plays in the source's own player, which stays on screen.")}>{t("Video")}</Badge>;
  if (track.availability === "external") return <Badge title={t("Plays on the source's own site.")}>{t("Opens in browser")}</Badge>;
  return null;
}

/** A list that is already complete, such as search results. */
export function StaticTrackList(props: Omit<Props, "total" | "item" | "tracks"> & { items: Track[]; tracks?: Tracks }) {
  const { items, tracks, ...rest } = props;
  const item = useCallback((i: number) => items[i], [items]);
  return <TrackList total={items.length} item={item} tracks={tracks ?? { type: "list", tracks: items }} {...rest} />;
}
