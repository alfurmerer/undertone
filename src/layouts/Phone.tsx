// The app on a phone: pages above, a small player and the tabs below.

import {
  ArrowLeft, Ellipsis, House, Image, Library, Search, SkipForward, WandSparkles,
} from "lucide-react";
import { Cover, cx, IconButton } from "@/components/base";
import { EmbedSlot } from "@/components/Embed";
import { GitHubMark } from "@/components/GitHubMark";
import { PlayButton } from "@/components/Transport";
import { t, useLanguage } from "@/i18n";
import { api } from "@/services/api";
import { RELEASES } from "@/services/links";
import { useLibrary } from "@/stores/library";
import { back, currentVisit, go, useNav } from "@/stores/nav";
import { act, usePlayer, usePosition } from "@/stores/player";
import { useSettings } from "@/stores/settings";
import { openDialog, openMenuBelow, useUi } from "@/stores/ui";
import type { PageId } from "@/themes/appearance";
import { PageView } from "./PageView";
import { PAGE_INFO } from "./Sidebar";
import { QuickSearch } from "./TopBar";

export function PhoneShell() {
  const embedded = usePlayer((s) => s.embed !== null);
  return (
    <div className="flex h-full flex-col pt-(--safe-top)">
      <Top />
      <PageView />
      <div className="relative z-20 px-2 pb-[max(0.375rem,var(--safe-bottom))]">
        {embedded && <EmbedSlot className="mb-1.5 h-52" />}
        <div className="glass pane overflow-hidden">
          <SmallPlayer />
          <Tabs />
        </div>
      </div>
    </div>
  );
}

function Top() {
  useLanguage();
  const deep = useNav((s) => s.index > 0);
  const searching = useNav((s) => currentVisit(s).view.page === "search");
  return (
    <header className="flex h-13 shrink-0 items-center gap-1 px-2">
      {deep ? (
        <IconButton size={42} label={t("Back")} onClick={back}><ArrowLeft className="size-5.5" /></IconButton>
      ) : (
        <span className="w-2" />
      )}
      {searching ? (
        <QuickSearch wide />
      ) : (
        <>
          <span className="flex-1 truncate text-[17px] font-bold tracking-tight">{!deep && "Undertone"}</span>
          <IconButton size={42} label={t("Change background")} onClick={() => openDialog({ type: "background" })}><Image className="size-5" /></IconButton>
        </>
      )}
    </header>
  );
}

function SmallPlayer() {
  useLanguage();
  const track = usePlayer((s) => s.track);
  const total = usePlayer((s) => s.durationSecs);
  const position = usePosition(500);
  if (!track) return null;
  return (
    <div aria-label={t("Player")} role="group" className="relative flex h-15 items-center gap-1 border-b border-line pr-2">
      <button type="button" aria-label={t("Open now playing")} onClick={() => useUi.setState({ nowPlaying: true })} className="flex h-full min-w-0 flex-1 items-center gap-3 pl-2 text-left">
        <Cover art={track.art} size="s" className="size-11 rounded-md" />
        <span className="min-w-0">
          <span className="block truncate font-semibold">{track.title}</span>
          <span className="block truncate text-[13px] text-dim">{track.artist || t("Unknown artist")}</span>
        </span>
      </button>
      <PlayButton size={42} />
      <IconButton size={42} label={t("Next")} onClick={() => act(api.next())} className="text-text!"><SkipForward className="size-5 fill-current" /></IconButton>
      <span aria-hidden className="absolute bottom-0 left-0 h-0.5 bg-accent" style={{ width: `${total ? Math.min(100, (position / total) * 100) : 0}%` }} />
    </div>
  );
}

const TABS = [
  { page: "home", name: "Home", icon: House },
  { page: "search", name: "Search", icon: Search },
  { page: "recommended", name: "For you", icon: WandSparkles },
  { page: "library", name: "Library", icon: Library },
] as const satisfies { page: PageId; name: string; icon: typeof House }[];

function Tabs() {
  const page = useNav((s) => currentVisit(s).view.page);
  const order = useSettings((s) => s.appearance.sidebarOrder);
  const playlists = useLibrary((s) => s.playlists);
  const onTab = TABS.some((x) => x.page === page);
  const more = (at: HTMLElement) =>
    openMenuBelow(at, [
      ...order.filter((id) => !TABS.some((x) => x.page === id)).map((id) => {
        const Icon = PAGE_INFO[id].icon;
        return { label: t(PAGE_INFO[id].name), icon: <Icon />, run: () => go({ page: id }) };
      }),
      "line",
      ...playlists.slice(0, 12).map((p) => ({ label: p.name, run: () => go({ page: "playlist", id: p.id }) })),
      "line",
      { label: t("Updates on GitHub"), icon: <GitHubMark />, run: () => act(api.openPage(RELEASES)) },
    ]);
  const look = (on: boolean) => cx("flex h-14 min-w-0 flex-1 flex-col items-center justify-center gap-0.5 text-[11px] font-semibold transition-colors", on ? "text-accent" : "text-dim");
  return (
    <nav aria-label={t("Pages")} className="flex">
      {TABS.map(({ page: id, name, icon: Icon }) => (
        <button key={id} type="button" aria-current={id === page ? "page" : undefined} onClick={() => go({ page: id })} className={look(id === page)}>
          <Icon className="size-5.5" strokeWidth={id === page ? 2.3 : 1.9} />
          <span className="max-w-full truncate px-0.5">{t(name)}</span>
        </button>
      ))}
      <button type="button" aria-haspopup="menu" onClick={(e) => more(e.currentTarget)} className={look(!onTab)}>
        <Ellipsis className="size-5.5" />
        <span>{t("More")}</span>
      </button>
    </nav>
  );
}
