import { useCallback, useEffect, useReducer, useRef } from "react";
import { errorText } from "@/services/api";
import type { Page } from "@/services/types";
import { toast } from "@/stores/ui";

const SIZE = 100;
/** Pages kept in memory; those furthest from view go first. */
const KEEP = 24;

interface Cache<T> {
  key: string;
  total: number | null;
  pages: Map<number, T[]>;
  loading: Set<number>;
  /** Pages from before the last change, shown until their reload arrives. */
  stale: Set<number>;
  center: number;
}

export interface Paged<T> {
  /** Null until the first answer. */
  total: number | null;
  item: (index: number) => T | undefined;
  /** Loads whatever is missing between two rows. */
  need: (from: number, to: number) => void;
  /** Everything loaded so far, by row. */
  loaded: () => Map<number, T>;
}

/**
 * Reads a long list piece by piece. A new `key` starts over; a new `version`
 * refreshes what is on screen without flicker.
 */
export function usePaged<T>(key: string, version: number, fetch: (offset: number, limit: number) => Promise<Page<T>>): Paged<T> {
  const [, redraw] = useReducer((n: number) => n + 1, 0);
  const fresh = (): Cache<T> => ({ key, total: null, pages: new Map(), loading: new Set(), stale: new Set(), center: 0 });
  const ref = useRef<Cache<T>>(null);
  if (ref.current?.key !== key) ref.current = fresh();
  const fetcher = useRef(fetch);
  fetcher.current = fetch;

  const load = useCallback((page: number) => {
    const cache = ref.current!;
    if (cache.loading.has(page) || (cache.pages.has(page) && !cache.stale.has(page))) return;
    cache.loading.add(page);
    fetcher.current(page * SIZE, SIZE).then(
      (result) => {
        // The list may have become a different one meanwhile.
        if (ref.current !== cache) return;
        cache.loading.delete(page);
        cache.stale.delete(page);
        cache.pages.set(page, result.items);
        cache.total = result.total;
        if (cache.pages.size > KEEP) {
          const furthest = [...cache.pages.keys()].sort((a, b) => Math.abs(b - cache.center) - Math.abs(a - cache.center));
          for (const old of furthest.slice(0, cache.pages.size - KEEP)) cache.pages.delete(old);
        }
        redraw();
      },
      (e) => {
        if (ref.current !== cache) return;
        cache.loading.delete(page);
        cache.total ??= 0;
        toast(errorText(e), "error");
        redraw();
      },
    );
  }, []);

  useEffect(() => {
    const cache = ref.current!;
    cache.stale = new Set(cache.pages.keys());
    // Requests already under way may hold the old state.
    cache.loading.clear();
    load(cache.center);
    for (const page of [cache.center - 1, cache.center + 1]) if (cache.pages.has(page)) load(page);
  }, [key, version, load]);

  const need = useCallback((from: number, to: number) => {
    const cache = ref.current!;
    const first = Math.floor(Math.max(0, from) / SIZE);
    const last = Math.floor(Math.max(0, to) / SIZE);
    cache.center = Math.floor((first + last) / 2);
    for (let page = first; page <= last; page++) load(page);
  }, [load]);

  const item = useCallback((index: number) => ref.current!.pages.get(Math.floor(index / SIZE))?.[index % SIZE], []);
  const loaded = useCallback(() => {
    const out = new Map<number, T>();
    for (const [page, items] of ref.current!.pages) items.forEach((value, i) => out.set(page * SIZE + i, value));
    return out;
  }, []);

  return { total: ref.current.total, item, need, loaded };
}
