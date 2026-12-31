import { useVirtualizer } from "@tanstack/react-virtual";
import { GripVertical, ListMusic, ListPlus, Sparkles, X } from "lucide-react";
import { type PointerEvent, useEffect, useRef, useState } from "react";
import { Cover, cx, Empty, IconButton, PlayingBars } from "@/components/base";
import { EmbedSlot } from "@/components/Embed";
import { isTouch, usePhone } from "@/hooks/usePhone";
import { usePaged } from "@/hooks/usePaged";
import { plural, t, useLanguage } from "@/i18n";
import { trackMenu } from "@/services/actions";
import { api } from "@/services/api";
import { duration } from "@/services/format";
import { act, usePlayer } from "@/stores/player";
import { openDialog, openMenu, useUi } from "@/stores/ui";

const ROW = 52;

export function QueuePanel() {
  useLanguage();
  const { queueLength, queueVersion, queueIndex, moving, similarTo, findingSimilar } = usePlayer();
  const scroller = useRef<HTMLDivElement>(null);
  const queue = usePaged("queue", queueVersion, async (offset, limit) => ({
    items: await api.queuePage(offset, limit),
    total: usePlayer.getState().queueLength,
  }));
  const rows = useVirtualizer({
    count: queueLength,
    getScrollElement: () => scroller.current,
    estimateSize: () => ROW,
    overscan: 6,
  });
  const items = rows.getVirtualItems();
  const [from, to] = [items[0]?.index ?? 0, items.at(-1)?.index ?? 0];
  useEffect(() => queue.need(from, to), [queue.need, from, to]);
  useEffect(() => {
    if (queueIndex !== null) rows.scrollToIndex(Math.max(0, queueIndex - 1), { align: "start" });
  }, []);

  const phone = usePhone();
  const embedded = usePlayer((s) => s.embed !== null);
  const [drag, setDrag] = useState<{ from: number; to: number } | null>(null);
  const grab = (index: number) => (e: PointerEvent) => {
    // A finger scrolls the list; it moves songs by their handle only.
    if (e.button !== 0 || (e.pointerType !== "mouse" && !(e.target as Element).closest("[data-grip]"))) return;
    const startY = e.clientY;
    let target = index;
    let started = false;
    const move = (e: globalThis.PointerEvent) => {
      // A few pixels of slack tell a click from a drag.
      if (!started && Math.abs(e.clientY - startY) < 6) return;
      started = true;
      const box = scroller.current!.getBoundingClientRect();
      if (e.clientY < box.top + 40) scroller.current!.scrollTop -= 10;
      if (e.clientY > box.bottom - 40) scroller.current!.scrollTop += 10;
      target = Math.min(queueLength - 1, Math.max(0, Math.floor((e.clientY - box.top + scroller.current!.scrollTop) / ROW)));
      setDrag({ from: index, to: target });
    };
    const drop = (e: globalThis.PointerEvent) => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", drop);
      window.removeEventListener("pointercancel", drop);
      setDrag(null);
      if (e.type === "pointerup" && started && target !== index) act(api.queueMove(index, target));
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", drop);
    window.addEventListener("pointercancel", drop);
  };

  return (
    <aside aria-label={t("Queue")} className={cx("rise-in flex flex-col overflow-hidden", phone ? "fixed inset-0 z-50 bg-base pt-(--safe-top) pb-(--safe-bottom)" : "glass pane min-h-0 flex-1")}>
      <header className="flex h-13 shrink-0 items-center gap-1 pr-2 pl-4.5">
        <h2 className="text-[16px] font-bold">{t("Queue")}</h2>
        <span className="mr-auto ml-1.5 text-[13px] text-dim">{queueLength > 0 && plural(queueLength, "{n} song", "{n} songs")}</span>
        {queueLength > 0 && (
          <>
            <IconButton
              size={32}
              label={t("Save as playlist")}
              onClick={async () => {
                const ids: number[] = [];
                for (let at = 0, more = true; more; at += 500) {
                  const rows = await api.queuePage(at, 500);
                  // A track can have been removed since it was queued.
                  ids.push(...rows.flatMap((r) => r.track.id ?? []));
                  more = rows.length === 500;
                }
                openDialog({ type: "playlist", tracks: { type: "ids", ids } });
              }}
            >
              <ListPlus className="size-4.5" />
            </IconButton>
            <button type="button" className="rounded-full px-2.5 py-1 text-[13px] font-semibold text-dim hover:bg-hover hover:text-text" onClick={() => act(api.queueClear())}>
              {t("Clear")}
            </button>
          </>
        )}
        {(phone || !embedded) && <IconButton size={32} label={t("Close queue")} onClick={() => useUi.setState({ queueOpen: false })}><X className="size-4.5" /></IconButton>}
      </header>
      {phone && embedded && <EmbedSlot level={51} className="mx-2 mb-2 h-52 shrink-0" />}
      {similarTo !== null && (
        <p className="flex shrink-0 items-center gap-2 px-4.5 pb-2.5 text-[13px] text-dim" aria-live="polite">
          <Sparkles className={cx("size-3.5 shrink-0 text-accent", findingSimilar && "animate-pulse")} />
          <span className="truncate" title={similarTo}>{findingSimilar ? t("Finding similar songs…") : t("Followed by songs like {title}", { title: similarTo })}</span>
        </p>
      )}
      <div ref={scroller} className="min-h-0 flex-1 overflow-y-auto px-2 pb-2">
        {queueLength === 0 && <Empty icon={<ListMusic strokeWidth={1.5} />} title={t("The queue is empty")} text={t("Play an album or add songs to see what comes next.")} />}
        <div className="relative" style={{ height: rows.getTotalSize() }}>
          {items.map((row) => {
            const entry = queue.item(row.index);
            const current = row.index === queueIndex;
            if (!entry) return <div key={row.key} className="skeleton absolute inset-x-1 h-10" style={{ transform: `translateY(${row.start}px)` }} />;
            const { track, uid } = entry;
            return (
              <div
                key={uid}
                onPointerDown={grab(row.index)}
                onClick={() => isTouch() && act(api.queuePlay(uid))}
                onDoubleClick={() => isTouch() || act(api.queuePlay(uid))}
                onContextMenu={(e) => {
                  e.preventDefault();
                  openMenu(e, [
                    { label: t("Play now"), run: () => act(api.queuePlay(uid)) },
                    { label: t("Remove from queue"), run: () => act(api.queueRemove(uid)) },
                    "line",
                    ...trackMenu([track], { tracks: { type: "list", tracks: [track] }, index: 0 }).slice(3),
                  ]);
                }}
                style={{ height: ROW, transform: `translateY(${row.start}px)` }}
                className={cx("group absolute inset-x-0 top-0 flex items-center gap-3 rounded-md px-2 hover:bg-raised", current && "bg-hover", !current && queueIndex !== null && row.index < queueIndex && "opacity-55", drag?.from === row.index && "opacity-40")}
              >
                <span className="relative">
                  <Cover art={track.art} size="s" className="size-9.5 rounded-sm" />
                  {current && <span className="absolute inset-0 grid place-items-center rounded-sm bg-black/55"><PlayingBars paused={!moving} /></span>}
                </span>
                <span className="min-w-0 flex-1">
                  <span className={cx("block truncate font-medium", current && "text-accent")}>{track.title}</span>
                  <span className="block truncate text-[13px] text-dim">{track.artist}</span>
                </span>
                <span className="text-[13px] text-dim tabular-nums group-hover:hidden">{duration(track.durationMs)}</span>
                <span data-grip className="hidden h-full w-9 touch-none place-items-center text-faint pointer-coarse:grid" onClick={(e) => e.stopPropagation()}><GripVertical className="size-4.5" /></span>
                <IconButton size={28} label={t("Remove from queue")} className="hidden group-hover:grid" onPointerDown={(e) => e.stopPropagation()} onClick={() => act(api.queueRemove(uid))}><X className="size-4" /></IconButton>
              </div>
            );
          })}
          {drag && drag.from !== drag.to && <div className="pointer-events-none absolute inset-x-2 h-0.5 rounded-full bg-accent" style={{ top: (drag.to > drag.from ? drag.to + 1 : drag.to) * ROW - 1 }} />}
        </div>
      </div>
    </aside>
  );
}
