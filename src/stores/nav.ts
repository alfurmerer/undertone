import { create } from "zustand";
import type { Collection, SearchKind } from "@/services/types";
import type { PageId } from "@/themes/appearance";

export type View =
  | { page: Exclude<PageId, "search">; tab?: string }
  | { page: "search"; query?: string; kind?: SearchKind }
  | { page: "album"; id: number }
  | { page: "artist"; id: number }
  | { page: "genre"; name: string }
  | { page: "playlist"; id: number }
  | { page: "collection"; collection: Collection };

interface Visit {
  key: number;
  view: View;
  scroll: number;
}

interface State {
  visits: Visit[];
  index: number;
}

const MAX_VISITS = 50;
let nextKey = 1;

export const useNav = create<State>(() => ({
  visits: [{ key: 0, view: { page: "home" }, scroll: 0 }],
  index: 0,
}));

export const currentVisit = (s: State): Visit => s.visits[s.index]!;

export function go(view: View): void {
  useNav.setState((s) => {
    if (JSON.stringify(currentVisit(s).view) === JSON.stringify(view)) return s;
    const visits = [...s.visits.slice(0, s.index + 1), { key: nextKey++, view, scroll: 0 }].slice(-MAX_VISITS);
    return { visits, index: visits.length - 1 };
  });
}

/** Changes the current page's tab without adding a step to "back". */
export function setTab(tab: string): void {
  useNav.setState((s) => ({
    visits: s.visits.map((v, i) => (i === s.index ? { ...v, scroll: 0, view: { ...v.view, tab } as View } : v)),
  }));
}

export const back = () => useNav.setState((s) => (s.index > 0 ? { index: s.index - 1 } : s));
export const forward = () => useNav.setState((s) => (s.index < s.visits.length - 1 ? { index: s.index + 1 } : s));

export function rememberScroll(key: number, scroll: number): void {
  const visit = useNav.getState().visits.find((v) => v.key === key);
  // Changed in place: nothing on screen depends on it.
  if (visit) visit.scroll = scroll;
}
