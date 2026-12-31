// Shows the current page and keeps its scroll position for "back".

import { lazy, Suspense, useLayoutEffect, useRef } from "react";
import { cx, Loading } from "@/components/base";
import { ErrorBoundary } from "@/components/ErrorBoundary";
import { ScrollContext } from "@/hooks/useScroller";
import { t, useLanguage } from "@/i18n";
import Home from "@/pages/Home";
import Library from "@/pages/Library";
import { currentVisit, rememberScroll, useNav, type View } from "@/stores/nav";
import { useSettings } from "@/stores/settings";

// Pages people may never open in a session load when first needed.
const Search = lazy(() => import("@/pages/Search"));
const Discover = lazy(() => import("@/pages/Discover"));
const Recommended = lazy(() => import("@/pages/Recommended"));
const Downloads = lazy(() => import("@/pages/Downloads"));
const Playlists = lazy(() => import("@/pages/Playlists"));
const PlaylistPage = lazy(() => import("@/pages/PlaylistPage"));
const Favorites = lazy(() => import("@/pages/Favorites"));
const Recent = lazy(() => import("@/pages/Recent"));
const EqualizerPage = lazy(() => import("@/pages/Equalizer"));
const VisualizerPage = lazy(() => import("@/pages/Visualizer"));
const Statistics = lazy(() => import("@/pages/Statistics"));
const Settings = lazy(() => import("@/pages/Settings"));
const AlbumPage = lazy(() => import("@/pages/details").then((m) => ({ default: m.AlbumPage })));
const ArtistPage = lazy(() => import("@/pages/details").then((m) => ({ default: m.ArtistPage })));
const GenrePage = lazy(() => import("@/pages/details").then((m) => ({ default: m.GenrePage })));
const CollectionPage = lazy(() => import("@/pages/details").then((m) => ({ default: m.CollectionPage })));

function render(view: View) {
  switch (view.page) {
    case "home": return <Home />;
    case "search": return <Search text={view.query ?? ""} kind={view.kind ?? "tracks"} />;
    case "recommended": return <Recommended />;
    case "discover": return <Discover />;
    case "library": return <Library tab={view.tab ?? "songs"} />;
    case "downloads": return <Downloads />;
    case "playlists": return <Playlists />;
    case "favorites": return <Favorites tab={view.tab ?? "songs"} />;
    case "recent": return <Recent />;
    case "equalizer": return <EqualizerPage />;
    case "visualizer": return <VisualizerPage />;
    case "statistics": return <Statistics tab={view.tab ?? "30"} />;
    case "settings": return <Settings tab={view.tab ?? "appearance"} />;
    case "album": return <AlbumPage key={view.id} id={view.id} />;
    case "artist": return <ArtistPage key={view.id} id={view.id} />;
    case "genre": return <GenrePage key={view.name} name={view.name} />;
    case "playlist": return <PlaylistPage key={view.id} id={view.id} />;
    case "collection": return <CollectionPage key={view.collection.providerRef} collection={view.collection} />;
  }
}

export function PageView() {
  useLanguage();
  const visit = useNav(currentVisit);
  const transitions = useSettings((s) => s.appearance.effects.pageTransitions);
  const scroller = useRef<HTMLElement>(null);
  const tab = "tab" in visit.view ? visit.view.tab : undefined;

  useLayoutEffect(() => {
    const element = scroller.current!;
    const target = visit.scroll;
    element.scrollTop = target;
    if (!target) return;
    // Lists reach their full height only once their first rows arrive.
    const started = performance.now();
    let handle = 0;
    const settle = () => {
      if (Math.abs(element.scrollTop - target) > 2 && performance.now() - started < 1500) {
        element.scrollTop = target;
        handle = requestAnimationFrame(settle);
      }
    };
    const stop = () => cancelAnimationFrame(handle);
    handle = requestAnimationFrame(settle);
    element.addEventListener("wheel", stop, { once: true, passive: true });
    element.addEventListener("touchstart", stop, { once: true, passive: true });
    return () => {
      stop();
      element.removeEventListener("wheel", stop);
      element.removeEventListener("touchstart", stop);
    };
  }, [visit.key, tab]);

  return (
    <ScrollContext.Provider value={scroller}>
      <main
        ref={scroller}
        onScroll={(e) => rememberScroll(visit.key, e.currentTarget.scrollTop)}
        className="min-h-0 flex-1 overflow-x-hidden overflow-y-auto [scrollbar-gutter:stable] pointer-coarse:[scrollbar-width:none]"
      >
        <div key={visit.key} className={cx("mx-auto max-w-[1900px] px-7 pt-3 pb-8 max-[699px]:px-4 max-[699px]:pt-1", transitions && "page-in")}>
          <ErrorBoundary resetKey={visit.key}>
            <Suspense fallback={<Loading label={t("Loading…")} />}>{render(visit.view)}</Suspense>
          </ErrorBoundary>
        </div>
      </main>
    </ScrollContext.Provider>
  );
}
