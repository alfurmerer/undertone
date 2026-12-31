// Rows of recommended albums, kept while the app runs so that Home and the
// Recommended page do not ask twice.

import { create } from "zustand";
import { api, errorText } from "@/services/api";
import type { Row } from "@/services/types";
import { useLibrary } from "./library";
import { useSettings } from "./settings";
import { toast } from "./ui";

interface State {
  rows: Row[];
  busy: boolean;
  error: string | null;
  /** The row being chosen afresh. */
  renewing: string | null;
}

export const useRecommended = create<State>(() => ({ rows: [], busy: false, error: null, renewing: null }));

/** Today on the user's own calendar, in days since 1970. */
export const today = (now = new Date()) => Math.floor(Date.UTC(now.getFullYear(), now.getMonth(), now.getDate()) / 86_400_000);

export const EVERY_ROW = 99;

let asked = { key: "", count: 0 };

const place = (rows: Row[], row: Row) => [...rows.filter((r) => r.id !== row.id), row].sort((a, b) => a.place - b.place);

/** Loads the first `count` rows unless they are here already. */
export function loadRecommended(count: number, force = false): void {
  const { localOnly } = useSettings.getState().settings.privacy;
  const sources = useLibrary.getState().sources.filter((s) => s.enabled && s.configured && s.capabilities.albums);
  const key = `${today()} ${localOnly} ${sources.map((s) => s.id).join()}`;
  if (!force && asked.key === key && asked.count >= count) return;
  const fresh = asked.key !== key;
  const request = { key, count };
  asked = request;
  if (localOnly || !sources.length) return useRecommended.setState({ rows: [], busy: false, error: null });
  useRecommended.setState((s) => ({ rows: fresh ? [] : s.rows, busy: true, error: null }));
  const current = () => asked === request;
  api
    .recommended(today(), count, null, (row) => current() && useRecommended.setState((s) => ({ rows: place(s.rows, row) })))
    .then(
      () => current() && useRecommended.setState({ busy: false }),
      (e) => {
        if (!current()) return;
        // Asked again on the next visit.
        asked = { key: "", count: 0 };
        useRecommended.setState({ busy: false, error: errorText(e) });
      },
    );
}

/** Draws another selection for one row. */
export function renewRow(id: string): void {
  if (useRecommended.getState().renewing) return;
  useRecommended.setState({ renewing: id });
  api
    .recommended(today(), EVERY_ROW, id, (row) => useRecommended.setState((s) => ({ rows: place(s.rows, row) })))
    .catch((e) => toast(errorText(e), "error"))
    .finally(() => useRecommended.setState({ renewing: null }));
}
