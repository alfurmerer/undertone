import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";
import { api } from "@/services/api";
import type { Download, DownloadNotice, Playlist, Source } from "@/services/types";
import { t } from "@/i18n";
import { toast, useUi } from "./ui";

interface State {
  /** Goes up when anything in the library changed; lists reload on it. */
  version: number;
  playlists: Playlist[];
  sources: Source[];
}

export const useLibrary = create<State>(() => ({ version: 0, playlists: [], sources: [] }));

interface Transfer {
  received: number;
  total: number | null;
  bytesPerSec: number;
}

interface Transfers {
  /** Goes up when a download was added, changed state or finished. */
  version: number;
  /** Everything not finished yet, in order. */
  waiting: Download[];
  /** Speed and progress of those under way. */
  running: Record<number, Transfer>;
}

export const useTransfers = create<Transfers>(() => ({ version: 0, waiting: [], running: {} }));

export const isActive = (d: Download) => d.status === "running" || d.status === "queued";

async function reloadTransfers(): Promise<void> {
  const { items } = await api.downloads(false, 0, 500);
  useTransfers.setState((s) => ({
    version: s.version + 1,
    waiting: items,
    running: Object.fromEntries(items.filter((d) => d.status === "running" && s.running[d.id]).map((d) => [d.id, s.running[d.id]!])),
  }));
}

export async function reloadSources(): Promise<void> {
  useLibrary.setState({ sources: await api.sources() });
}

export function sourceName(id: string): string {
  return useLibrary.getState().sources.find((s) => s.id === id)?.name ?? id;
}

async function reloadPlaylists(): Promise<void> {
  useLibrary.setState({ playlists: await api.playlists() });
}

export async function initLibrary(): Promise<void> {
  let timer: number | undefined;
  await Promise.all([
    listen("library", () => {
      // A big import reports many changes; answer them once.
      timer ??= window.setTimeout(() => {
        timer = undefined;
        useLibrary.setState((s) => ({ version: s.version + 1 }));
        void reloadPlaylists();
      }, 120);
    }),
    listen<{ done: number; total: number }>("scan", ({ payload }) => useUi.setState({ scan: payload })),
    listen<{ added: number; offline: string[] } | null>("scanned", ({ payload }) => {
      useUi.setState({ scan: null });
      if (payload?.added) toast(t("Added {n} songs to your library.", { n: payload.added.toLocaleString() }));
      if (payload?.offline.length) {
        toast(t("Could not reach {folder}. Its songs stay listed.", { folder: payload.offline[0]! }), "error");
      }
    }),
    listen<{ level: "error" | "info"; message: string }>("toast", ({ payload }) =>
      toast(payload.message, payload.level)),
    listen("nothing-similar", () => toast(t("No similar songs were found."), "error")),
    listen<DownloadNotice>("download", ({ payload }) => {
      if (payload.type === "progress") {
        const { id, received, total, bytesPerSec } = payload;
        useTransfers.setState((s) => ({ running: { ...s.running, [id]: { received, total, bytesPerSec } } }));
      } else {
        void reloadTransfers();
        if (payload.type === "finished") toast(t("Downloaded {title}.", { title: payload.title }));
      }
    }),
    reloadPlaylists(),
    reloadSources(),
    reloadTransfers(),
  ]);
}
