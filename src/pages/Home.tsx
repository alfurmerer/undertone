import {
  AudioLines, CalendarDays, Flame, FolderPlus, Heart, History, Link2, Play, Radio, Shuffle, WandSparkles,
} from "lucide-react";
import { type CSSProperties, type ReactNode, useEffect } from "react";
import { Bars } from "@/components/Bars";
import { AlbumCard, ArtistCard, CollectionCard, PlaylistCard, Shelf } from "@/components/Card";
import { Button, Cover, cx, PlayingBars } from "@/components/base";
import { GenreGrid, GenreTile } from "@/components/GenreTile";
import { Greeting, useWelcomeFont } from "@/components/Greeting";
import { joined, PlayButtons } from "@/components/page";
import { StaticTrackList } from "@/components/TrackList";
import { useAsync } from "@/hooks/useAsync";
import { plural, t, useLanguage } from "@/i18n";
import { addFolders, addMusicFolder, playRow, sameTrack } from "@/services/actions";
import { api } from "@/services/api";
import { longDuration } from "@/services/format";
import { periods } from "@/services/listening";
import type { Album, Stats, Track, Tracks } from "@/services/types";
import { useLibrary } from "@/stores/library";
import { go } from "@/stores/nav";
import { playTracks, usePlayer } from "@/stores/player";
import { loadRecommended, today, useRecommended } from "@/stores/recommended";
import { isMobile, useSettings } from "@/stores/settings";
import { openDialog, useUi } from "@/stores/ui";
import type { HomeSection } from "@/themes/appearance";
import { PHONE_MUSIC } from "./settings/Other";
import { RecommendedRow } from "./Recommended";

/** Rows of recommended albums on Home; the rest have their own page. */
const ROWS = 3;

export default function Home() {
  const version = useLibrary((s) => s.version);
  const playlists = useLibrary((s) => s.playlists);
  const { homeOrder, homeHidden } = useSettings((s) => s.appearance);
  const day = today();
  const loaded = useAsync(async () => {
    const [recent, albums, plays, lists, stats, songs, picks, artists, genres, hearts] = await Promise.all([
      api.recent(0, 12),
      api.albums({ sort: "added", offset: 0, limit: 18 }),
      api.tracks({ sort: "plays", descending: true, limit: 6 }),
      api.favoriteLists(),
      api.stats(30),
      api.tracks({ limit: 1 }),
      api.picks(day, 24),
      api.topArtists(18),
      api.genres(),
      api.tracks({ favorites: true, limit: 1 }),
    ]);
    return {
      recent: recent.items, albums: albums.items, plays: plays.items.filter((x) => x.playCount > 0), lists, stats,
      songs: songs.total, picks, artists, genres, hearts: hearts.total,
    };
  }, [version, day]);
  const data = loaded.data;
  if (!data) return null;
  if (!data.songs && !data.recent.length) return <Welcome />;

  // The album of the day and its neighbours; the others are for rediscovery.
  const [featured, ...rest] = data.picks;
  const beside = rest.slice(0, 4);
  const sections: Record<HomeSection, ReactNode> = {
    quick: <Quick key="quick" songs={data.songs} hearts={data.hearts} played={data.plays.length > 0} />,
    today: featured && <Today key="today" album={featured} beside={beside} />,
    continue: data.recent.length > 0 && (
      <section key="continue" className="mb-9">
        <h2 className="mb-3 text-xl font-bold">{t("Pick up where you left off")}</h2>
        <div className="grid grid-cols-[repeat(auto-fill,minmax(230px,1fr))] gap-2.5">
          {data.recent.map((track, i) => <Tile key={`${track.provider}${track.providerRef}`} track={track} tracks={{ type: "list", tracks: data.recent }} index={i} />)}
        </div>
      </section>
    ),
    recommended: <Recommendations key="recommended" />,
    added: data.albums.length > 0 && (
      <Shelf key="added" title={t("New in your library")} action={<Button look="ghost" onClick={() => go({ page: "library", tab: "albums" })}>{t("All albums")}</Button>}>
        {data.albums.map((a) => <AlbumCard key={a.id} album={a} />)}
      </Shelf>
    ),
    rediscover: rest.length > 4 && (
      <Shelf key="rediscover" title={t("Rediscover")} action={<Button look="ghost" onClick={() => go({ page: "recommended" })}>{t("More for today")}</Button>}>
        {rest.slice(4).map((a) => <AlbumCard key={a.id} album={a} />)}
      </Shelf>
    ),
    artists: data.artists.length > 1 && (
      <Shelf key="artists" title={t("Your artists")} action={<Button look="ghost" onClick={() => go({ page: "library", tab: "artists" })}>{t("All artists")}</Button>}>
        {data.artists.map((a) => <ArtistCard key={a.id} artist={a} />)}
      </Shelf>
    ),
    mostPlayed: data.plays.length > 0 && (
      <section key="mostPlayed" className="mb-9">
        <h2 className="mb-3 text-xl font-bold">{t("Most played")}</h2>
        <StaticTrackList items={data.plays} detail={(x) => plural(x.playCount, "{n} play", "{n} plays")} />
      </section>
    ),
    genres: data.genres.length > 0 && (
      <section key="genres" className="mb-9">
        <header className="mb-3 flex items-center justify-between">
          <h2 className="text-xl font-bold">{t("Genres")}</h2>
          <Button look="ghost" onClick={() => go({ page: "library", tab: "genres" })}>{t("All genres")}</Button>
        </header>
        <GenreGrid>
          {data.genres.slice(0, 12).map(([name, songs]) => (
            <GenreTile key={name} name={name} detail={plural(songs, "{n} song", "{n} songs")} onClick={() => go({ page: "genre", name })} />
          ))}
        </GenreGrid>
      </section>
    ),
    playlists: playlists.length > 0 && (
      <Shelf key="playlists" title={t("Your playlists")} action={<Button look="ghost" onClick={() => go({ page: "playlists" })}>{t("All playlists")}</Button>}>
        {playlists.slice(0, 18).map((p) => <PlaylistCard key={p.id} playlist={p} />)}
      </Shelf>
    ),
    favorites: data.lists.albums.length + data.lists.collections.length > 0 && (
      <Shelf key="favorites" title={t("Favorites")} action={<Button look="ghost" onClick={() => go({ page: "favorites" })}>{t("All favorites")}</Button>}>
        {[
          ...data.lists.albums.slice(0, 10).map((a) => <AlbumCard key={`a${a.id}`} album={a} />),
          ...data.lists.collections.slice(0, 10).map((c) => <CollectionCard key={c.provider + c.providerRef} item={c} showSource />),
        ]}
      </Shelf>
    ),
    stats: data.stats.plays > 0 && <Listening key="stats" stats={data.stats} />,
  };
  return (
    <Headings>
      <Greeting />
      {homeOrder.filter((id) => !homeHidden.includes(id)).map((id) => sections[id])}
    </Headings>
  );
}

/** Gives every heading on Home the font of the welcome, if that is wanted. */
function Headings({ children }: { children: ReactNode }) {
  const welcome = useSettings((s) => s.appearance.welcome);
  const family = useWelcomeFont(welcome);
  return <div className={cx(welcome.everywhere && "[&_h2]:font-(family-name:--heading)", welcome.everywhere && welcome.font === "instrument" && "[&_h2]:text-2xl! [&_h2]:font-normal!")} style={{ "--heading": family } as CSSProperties}>{children}</div>;
}

/** One press to have something playing. */
function Quick({ songs, hearts, played }: { songs: number; hearts: number; played: boolean }) {
  const actions = [
    songs > 0 && { name: t("Shuffle everything"), icon: <Shuffle />, run: () => playTracks({ type: "query", query: {} }, 0, true) },
    hearts > 0 && { name: t("Shuffle favorites"), icon: <Heart />, run: () => playTracks({ type: "query", query: { favorites: true } }, 0, true) },
    played && { name: t("Play your top songs"), icon: <Flame />, run: () => playTracks({ type: "query", query: { sort: "plays", descending: true } }, 0, false) },
    songs > 0 && { name: t("Play what you forgot"), icon: <History />, run: () => playTracks({ type: "query", query: { sort: "lastPlayed" } }, 0, false) },
    { name: t("Find a radio station"), icon: <Radio />, run: () => go({ page: "search", kind: "stations" }) },
    { name: t("See today's albums"), icon: <WandSparkles />, run: () => go({ page: "recommended" }) },
  ].filter((a) => !!a);
  return (
    <section aria-label={t("Quick start")} className="mb-9 grid grid-cols-[repeat(auto-fit,minmax(170px,1fr))] gap-2.5 max-[699px]:grid-cols-2 max-[699px]:gap-2 max-[699px]:text-[13.5px] max-[699px]:[&>:last-child:nth-child(odd)]:col-span-2 max-[699px]:leading-tight">
      {actions.map((a) => (
        <button key={a.name} type="button" onClick={a.run} className="glass group flex h-14 items-center gap-3 rounded-lg! px-3 text-left font-semibold transition-colors hover:bg-hover!">
          <span className="grid size-8.5 shrink-0 place-items-center rounded-full bg-accent text-ink transition-transform group-hover:scale-105 [&>svg]:size-4">{a.icon}</span>
          <span className="line-clamp-2 leading-tight">{a.name}</span>
        </button>
      ))}
    </section>
  );
}

/** A different album from the library every day, with a few more beside it. */
function Today({ album, beside }: { album: Album; beside: Album[] }) {
  const open = () => go({ page: "album", id: album.id });
  return (
    <section className="@container mb-9">
      <div className="grid gap-2.5 @3xl:grid-cols-[3fr_2fr]">
      <div className="glass relative flex min-w-0 items-center gap-6 overflow-hidden p-5 max-[699px]:gap-4 max-[699px]:p-4">
        <div aria-hidden className="absolute -top-1/2 -left-1/4 h-[200%] w-2/3 opacity-25 blur-3xl">
          <Cover art={album.art} size="s" className="size-full" />
        </div>
        <button type="button" onClick={open} aria-label={album.title} className="relative w-[clamp(110px,15vw,190px)] shrink-0 overflow-hidden rounded-lg shadow-xl shadow-black/30">
          <Cover art={album.art} size="m" className="aspect-square w-full" />
        </button>
        <div className="relative min-w-0">
          <p className="flex items-center gap-1.5 text-[13px] font-semibold text-accent"><CalendarDays className="size-4" />{t("Album of the day")}</p>
          <button type="button" onClick={open} className="mt-1 line-clamp-2 text-left text-[clamp(1.3rem,2.4vw,2.1rem)] leading-[1.12] font-bold tracking-tight text-balance hover:underline">{album.title || t("Unknown album")}</button>
          <p className="mt-1 truncate text-dim">{joined(album.artist, album.year, plural(album.trackCount, "{n} song", "{n} songs"), longDuration(album.durationMs))}</p>
          <div className="mt-4 flex flex-wrap items-center gap-2 max-[699px]:[&>*:nth-child(3)]:hidden"><PlayButtons tracks={{ type: "query", query: { albumId: album.id, sort: "album" } }} /></div>
        </div>
      </div>
      {beside.length > 0 && (
        <div className="grid min-w-0 grid-cols-2 gap-2.5">
          {beside.map((a) => (
            <button key={a.id} type="button" onClick={() => go({ page: "album", id: a.id })} className="glass flex min-w-0 items-center gap-3 overflow-hidden rounded-lg! p-2.5 text-left transition-colors hover:bg-hover!">
              <Cover art={a.art} size="s" className="size-16 rounded-md" />
              <span className="min-w-0">
                <span className="line-clamp-2 leading-snug font-semibold">{a.title || t("Unknown album")}</span>
                <span className="block truncate text-[13px] text-dim">{a.artist}</span>
              </span>
            </button>
          ))}
        </div>
      )}
      </div>
    </section>
  );
}

/** The first rows of the Recommended page. Shows nothing while offline. */
function Recommendations() {
  const sources = useLibrary((s) => s.sources);
  const localOnly = useSettings((s) => s.settings.privacy.localOnly);
  const rows = useRecommended((s) => s.rows);
  const day = today();
  useEffect(() => loadRecommended(ROWS), [sources, localOnly, day]);
  if (!rows.length) return null;
  return (
    <>
      {rows.slice(0, ROWS).map((row) => <RecommendedRow key={row.id} row={row} />)}
      <div className="-mt-5 mb-9 flex justify-center">
        <Button icon={<WandSparkles className="size-4" />} onClick={() => go({ page: "recommended" })}>{t("More recommended albums")}</Button>
      </div>
    </>
  );
}

function Tile({ track, tracks, index }: { track: Track; tracks: Tracks; index: number }) {
  const current = usePlayer((s) => sameTrack(s.track, track));
  const moving = usePlayer((s) => s.moving);
  return (
    <button type="button" onClick={() => playRow(track, tracks, index)} className="group glass flex items-center gap-3 overflow-hidden rounded-lg! pr-4 text-left transition-colors hover:bg-hover!">
      <span className="relative">
        <Cover art={track.art} size="s" className="size-15" />
        <span className={cx("absolute inset-0 grid place-items-center bg-black/50 text-white transition-opacity", current ? "opacity-100" : "opacity-0 group-hover:opacity-100")}>
          {current ? <PlayingBars paused={!moving} /> : <Play className="size-5 fill-current" />}
        </span>
      </span>
      <span className="min-w-0">
        <span className={cx("block truncate font-semibold", current && "text-accent")}>{track.title}</span>
        <span className="block truncate text-[13px] text-dim">{track.artist}</span>
      </span>
    </button>
  );
}

function Listening({ stats }: { stats: Stats }) {
  const language = useLanguage();
  return (
    <section className="glass mb-9 p-6">
      <div className="flex items-center justify-between gap-4">
        <h2 className="text-xl font-bold">{t("Your last 30 days")}</h2>
        <Button look="ghost" onClick={() => go({ page: "statistics" })}>{t("All statistics")}</Button>
      </div>
      <p className="mt-1 text-dim">{joined(plural(stats.plays, "{n} song played", "{n} songs played"), longDuration(stats.msPlayed))}</p>
      <div className="mt-5 grid gap-x-10 gap-y-6 lg:grid-cols-[3fr_2fr]">
        <Bars label={t("Listening time")} bars={periods(stats.daily, new Date(), language)} format={longDuration} height={112} />
        <ol className="space-y-1.5">
          {stats.topArtists.slice(0, 5).map(([name, plays]) => (
            <li key={name} className="flex justify-between gap-4">
              <span className="truncate font-medium">{name}</span>
              <span className="shrink-0 text-dim tabular-nums">{plural(plays, "{n} play", "{n} plays")}</span>
            </li>
          ))}
        </ol>
      </div>
    </section>
  );
}

/** Shown until there is any music. */
function Welcome() {
  const { musicDir, settings } = useSettings();
  const scan = useUi((s) => s.scan);
  const dirs = settings.general.libraryDirs;
  return (
    <Headings>
      <Greeting />
      <div className="glass mb-9 px-[clamp(1.5rem,5vw,4rem)] py-[clamp(2rem,6vh,4rem)]">
        <AudioLines className="size-11 text-accent" strokeWidth={1.6} />
        <h2 className="mt-5 text-4xl font-bold tracking-tight text-balance">{t("Bring your music in")}</h2>
        <p className="mt-3 max-w-prose text-[15px] text-dim text-pretty">
          {dirs.length && !isMobile() ? t("No songs were found in the folders you added. Add another one, or start with something online.") : isMobile() ? PHONE_MUSIC() : t("Undertone plays the files you own. Choose the folder they are in: nothing is moved, copied or uploaded.")}
        </p>
        <div className="mt-7 flex flex-wrap gap-2.5">
          {!isMobile() && musicDir && !dirs.includes(musicDir) && (
            <Button look="solid" className="h-11!" disabled={!!scan} icon={<FolderPlus className="size-4.5" />} onClick={() => addFolders([musicDir], dirs)}>{t("Use {folder}", { folder: musicDir })}</Button>
          )}
          <Button className="h-11!" icon={<FolderPlus className="size-4.5" />} look={isMobile() ? "solid" : "soft"} onClick={() => void addMusicFolder()}>{isMobile() ? t("Look for music on this phone") : t("Choose a folder")}</Button>
        </div>
        <div className="mt-9 border-t border-line pt-6">
          <h2 className="font-semibold">{t("Or listen without any files")}</h2>
          <div className="mt-3 -ml-3 flex flex-wrap gap-2 max-[699px]:flex-col max-[699px]:items-start">
            <Button look="ghost" icon={<Radio className="size-4" />} onClick={() => go({ page: "search", kind: "stations" })}>{t("Find a radio station")}</Button>
            <Button look="ghost" icon={<AudioLines className="size-4" />} onClick={() => go({ page: "discover" })}>{t("Browse free music")}</Button>
            <Button look="ghost" icon={<Link2 className="size-4" />} onClick={() => openDialog({ type: "stream" })}>{t("Add a stream address")}</Button>
          </div>
        </div>
      </div>
      <Recommendations />
    </Headings>
  );
}
