import {
  ArrowUpRight, AudioLines, AudioWaveform, ChartNoAxesColumn, Clock3, Compass, Download, Heart, House, Image, Library, ListMusic, PanelLeftClose,
  PanelLeftOpen, Plus, Search, Settings, SlidersVertical, Sparkles, WandSparkles,
} from "lucide-react";
import type { ComponentType } from "react";
import { useMedia } from "@/hooks/useMedia";
import { cx, IconButton } from "@/components/base";
import { GitHubMark } from "@/components/GitHubMark";
import { t, useLanguage } from "@/i18n";
import { playlistMenu } from "@/services/actions";
import { api } from "@/services/api";
import { RELEASES } from "@/services/links";
import { isActive, useLibrary, useTransfers } from "@/stores/library";
import { currentVisit, go, useNav, type View } from "@/stores/nav";
import { act } from "@/stores/player";
import { patchAppearance, useSettings } from "@/stores/settings";
import { openDialog, openMenu, useUi } from "@/stores/ui";
import type { PageId } from "@/themes/appearance";

export const PAGE_INFO: Record<PageId, { name: string; icon: ComponentType<{ className?: string }> }> = {
  home: { name: "Home", icon: House },
  search: { name: "Search", icon: Search },
  recommended: { name: "Recommended", icon: WandSparkles },
  discover: { name: "Discover", icon: Compass },
  library: { name: "Library", icon: Library },
  downloads: { name: "Downloads", icon: Download },
  playlists: { name: "Playlists", icon: ListMusic },
  favorites: { name: "Favorites", icon: Heart },
  recent: { name: "Recently Played", icon: Clock3 },
  equalizer: { name: "Equalizer", icon: SlidersVertical },
  visualizer: { name: "Visualizer", icon: AudioWaveform },
  statistics: { name: "Statistics", icon: ChartNoAxesColumn },
  settings: { name: "Settings", icon: Settings },
};

/** The sidebar entry a page belongs to. */
function section(view: View): PageId {
  switch (view.page) {
    case "album":
    case "artist":
    case "genre":
      return "library";
    case "playlist":
      return "playlists";
    case "collection":
      return "search";
    default:
      return view.page;
  }
}

export function Sidebar() {
  useLanguage();
  const { sidebar, sidebarOrder, sidebarHidden, sidebarPlaylists, interface: material } = useSettings((s) => s.appearance);
  const islands = material === "islands";
  const view = useNav((s) => currentVisit(s).view);
  const playlists = useLibrary((s) => s.playlists);
  const transfers = useTransfers((s) => s.waiting.filter(isActive).length);
  const scan = useUi((s) => s.scan);
  // A small window has better uses for the space.
  const narrow = useMedia("(max-width: 860px)");
  const icons = narrow || sidebar === "icons";
  const active = section(view);
  const pages = sidebarOrder.filter((id) => !sidebarHidden.includes(id));

  return (
    <nav aria-label={t("Main")} className={cx("glass pane flex shrink-0 flex-col overflow-hidden", islands ? "size-full" : icons ? "w-16" : "w-56")}>
      <div data-tauri-drag-region className={cx("flex h-13 shrink-0 items-center", icons ? "justify-center" : "justify-between pr-2 pl-4.5")}>
        {!icons && (
          <span data-tauri-drag-region className="flex items-center gap-2 text-[17px] font-bold tracking-tight">
            <AudioLines className="size-5 text-accent" />
            Undertone
          </span>
        )}
        {!narrow && <IconButton size={32} label={icons ? t("Expand sidebar") : t("Collapse sidebar")} onClick={() => patchAppearance({ sidebar: icons ? "full" : "icons" })}>
          {icons ? <PanelLeftOpen className="size-4.5" /> : <PanelLeftClose className="size-4.5" />}
        </IconButton>}
      </div>
      {/* Pages and playlists scroll as one, so that a low window keeps its footer. */}
      <div className="min-h-0 flex-1 overflow-y-auto pb-2.5 [scrollbar-width:none] [&:hover]:[scrollbar-width:thin]">
      <ul className="hues flex flex-col gap-0.5 px-2.5">
        {pages.map((id) => {
          const { name, icon: Icon } = PAGE_INFO[id];
          const busy = id === "downloads" && transfers > 0;
          return (
            <li key={id}>
              <button
                type="button"
                aria-label={t(name)}
                title={icons ? t(name) : undefined}
                aria-current={active === id ? "page" : undefined}
                onClick={() => go({ page: id })}
                className={cx(
                  "relative flex h-9.5 w-full items-center gap-3 rounded-md font-medium transition-colors",
                  icons ? "justify-center" : "px-3",
                  active === id ? "bg-hover text-text" : "text-dim hover:bg-raised hover:text-text",
                )}
              >
                <Icon className={cx("size-4.5 shrink-0", active === id && "text-accent")} />
                {!icons && t(name)}
                {busy && <span className={cx("size-1.5 rounded-full bg-accent", icons ? "absolute top-2 right-3" : "ml-auto")} />}
              </button>
            </li>
          );
        })}
      </ul>
      {sidebarPlaylists && !icons && (
        <>
          <div className="mt-4 mb-1 flex items-center justify-between pr-2 pl-5.5 text-[13px] font-semibold text-faint">
            {t("Playlists")}
            <IconButton size={28} label={t("New playlist")} onClick={() => openDialog({ type: "playlist" })}>
              <Plus className="size-4" />
            </IconButton>
          </div>
          <ul className="px-2.5">
            {playlists.map((p) => {
              const here = view.page === "playlist" && view.id === p.id;
              return (
                <li key={p.id}>
                  <button
                    type="button"
                    aria-current={here ? "page" : undefined}
                    onClick={() => go({ page: "playlist", id: p.id })}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      openMenu(e, playlistMenu(p));
                    }}
                    className={cx("flex h-8.5 w-full items-center gap-2 rounded-md px-3 text-left", here ? "bg-hover text-text" : "text-dim hover:bg-raised hover:text-text")}
                  >
                    <span className="truncate">{p.name}</span>
                    {p.rules && <Sparkles className="ml-auto size-3.5 shrink-0 text-faint" />}
                  </button>
                </li>
              );
            })}
          </ul>
        </>
      )}
      </div>
      {scan && (
        <div className={cx("mt-auto shrink-0 px-4 pt-3 pb-1 text-[13px] text-dim", icons && "px-3")}>
          {!icons && <p className="mb-1.5 truncate">{t("Reading your music…")} {scan.done.toLocaleString()} / {scan.total.toLocaleString()}</p>}
          <div className="h-1 overflow-hidden rounded-full bg-line">
            <div className="h-full rounded-full bg-accent" style={{ width: `${scan.total ? (scan.done / scan.total) * 100 : 0}%` }} />
          </div>
        </div>
      )}
      <Footer icons={icons} pushed={!!scan} />
    </nav>
  );
}

/** Where updates come from, and a shortcut to the backgrounds. */
function Footer({ icons, pushed }: { icons: boolean; pushed: boolean }) {
  const version = useSettings((s) => s.version);
  return (
    <div className={cx("shrink-0 px-2.5 pt-1.5 pb-2.5", !pushed && "mt-auto")}>
      <div className={cx("flex items-center gap-1 border-t border-line pt-2", icons && "flex-col")}>
        <button
          type="button"
          onClick={() => act(api.openPage(RELEASES))}
          title={t("Updates on GitHub")}
          aria-label={t("Updates on GitHub")}
          className={cx("group/git flex h-10 min-w-0 items-center gap-3 rounded-md text-left text-dim transition-colors hover:bg-raised hover:text-text", icons ? "w-full justify-center" : "flex-1 px-3")}
        >
          <GitHubMark className="size-4.5 shrink-0" />
          {!icons && (
            <>
              <span className="min-w-0 flex-1 leading-tight">
                <span className="block truncate text-[13px] font-semibold">GitHub</span>
                <span className="block truncate text-[11px] text-faint">{t("Updates")} · {version}</span>
              </span>
              <ArrowUpRight className="size-3.5 shrink-0 opacity-0 transition-opacity group-hover/git:opacity-100" />
            </>
          )}
        </button>
        <IconButton label={t("Change background")} onClick={() => openDialog({ type: "background" })}><Image className="size-4.5" /></IconButton>
      </div>
    </div>
  );
}
