import { ArrowDownWideNarrow, ArrowUpNarrowWide, Ellipsis, FolderPlus, Link2, RefreshCw, Shuffle, Tag } from "lucide-react";
import { useCallback, useMemo, useState } from "react";
import { AlbumCard, ArtistCard, CardGrid } from "@/components/Card";
import { Button, Empty, IconButton, Select } from "@/components/base";
import { PageTitle, Tabs } from "@/components/page";
import { TrackList } from "@/components/TrackList";
import { useAsync, useDebounced } from "@/hooks/useAsync";
import { usePaged } from "@/hooks/usePaged";
import { plural, t } from "@/i18n";
import { addMusicFolder } from "@/services/actions";
import { api } from "@/services/api";
import { ago } from "@/services/format";
import type { Track, TrackQuery, TrackSort, Tracks } from "@/services/types";
import { useLibrary } from "@/stores/library";
import { isMobile } from "@/stores/settings";
import { go, setTab } from "@/stores/nav";
import { act, playTracks } from "@/stores/player";
import { openDialog, openMenuBelow, useUi } from "@/stores/ui";

type Tab = "songs" | "albums" | "artists" | "genres";

export default function Library({ tab }: { tab: string }) {
  const [filter, setFilter] = useState("");
  const search = useDebounced(filter, 180);
  const scan = useUi((s) => s.scan);
  return (
    <>
      <PageTitle
        actions={
          <>
            <Button icon={<FolderPlus className="size-4" />} onClick={() => void addMusicFolder()}>{isMobile() ? t("Look for music") : t("Add folder")}</Button>
            <IconButton
              label={t("More")}
              onClick={(e) =>
                openMenuBelow(e.currentTarget, [
                  scan
                    ? { label: t("Stop reading files"), icon: <RefreshCw />, run: () => act(api.cancelScan()) }
                    : { label: t("Look for new and changed files"), icon: <RefreshCw />, run: () => act(api.scan()) },
                  { label: t("Add a stream"), icon: <Link2 />, run: () => openDialog({ type: "stream" }) },
                  { label: t("Find duplicates"), icon: <Tag />, run: () => openDialog({ type: "duplicates" }) },
                ])
              }
            >
              <Ellipsis className="size-5" />
            </IconButton>
          </>
        }
      >
        {t("Library")}
      </PageTitle>
      <Tabs<Tab>
        value={tab as Tab}
        onChange={setTab}
        tabs={[{ id: "songs", name: t("Songs") }, { id: "albums", name: t("Albums") }, { id: "artists", name: t("Artists") }, { id: "genres", name: t("Genres") }]}
      >
        {tab !== "genres" && (
          <input type="search" aria-label={t("Filter")} placeholder={t("Filter")} value={filter} onChange={(e) => setFilter(e.target.value)} className="field h-8.5! w-44" />
        )}
      </Tabs>
      {tab === "albums" ? <Albums search={search} /> : tab === "artists" ? <Artists search={search} /> : tab === "genres" ? <Genres /> : <Songs search={search} />}
    </>
  );
}

const SORTS: { id: TrackSort; name: string }[] = [
  { id: "title", name: "Title" }, { id: "artist", name: "Artist" }, { id: "album", name: "Album" },
  { id: "genre", name: "Genre" }, { id: "year", name: "Year" }, { id: "duration", name: "Length" },
  { id: "added", name: "Date added" }, { id: "plays", name: "Times played" }, { id: "lastPlayed", name: "Last played" },
];
const FORMATS = ["FLAC", "ALAC", "WAV", "MP3", "AAC", "OPUS", "VORBIS"];

// Kept while the app runs, so the list looks the same after a detour.
let songView: { sort: TrackSort; descending: boolean; codec: string } = { sort: "added", descending: true, codec: "" };

function detail(sort: TrackSort): ((track: Track) => string) | undefined {
  switch (sort) {
    case "genre": return (x) => x.genre;
    case "year": return (x) => (x.year ? String(x.year) : "");
    case "added": return (x) => (x.addedAt ? ago(x.addedAt) : "");
    case "plays": return (x) => (x.playCount ? plural(x.playCount, "{n} play", "{n} plays") : "");
    case "lastPlayed": return (x) => (x.lastPlayedAt ? ago(x.lastPlayedAt) : "");
    default: return undefined;
  }
}

/** Any part of the library as a sortable list. */
export function SongList({ base, search = "", empty }: { base?: TrackQuery; search?: string; empty?: React.ReactNode }) {
  const version = useLibrary((s) => s.version);
  const [view, setView] = useState(songView);
  const change = (patch: Partial<typeof view>) => {
    songView = { ...view, ...patch };
    setView(songView);
  };
  const query = useMemo<TrackQuery>(
    () => ({ ...base, search: search || undefined, sort: view.sort, descending: view.descending, codec: view.codec || undefined }),
    [JSON.stringify(base), search, view],
  );
  const songs = usePaged(JSON.stringify(query), version, (offset, limit) => api.tracks({ ...query, offset, limit }));
  const tracks = useMemo<Tracks>(() => ({ type: "query", query }), [query]);
  if (songs.total === 0 && !search && !view.codec && empty) return <>{empty}</>;
  return (
    <>
      <div className="mb-3 flex flex-wrap items-center gap-2">
        <Button icon={<Shuffle className="size-4" />} disabled={!songs.total} onClick={() => playTracks(tracks, 0, true)}>{t("Shuffle")}</Button>
        <span className="ml-1 text-dim">{songs.total !== null && plural(songs.total, "{n} song", "{n} songs")}</span>
        <span className="ml-auto" />
        <Select label={t("Audio format")} value={view.codec} onChange={(codec) => change({ codec })} choices={[{ id: "", name: t("Every format") }, ...FORMATS.map((id) => ({ id, name: id }))]} />
        <Select label={t("Sort by")} value={view.sort} onChange={(sort) => change({ sort, descending: ["added", "plays", "lastPlayed", "year"].includes(sort) })} choices={SORTS.map((s) => ({ id: s.id, name: t(s.name) }))} />
        <IconButton label={view.descending ? t("Descending") : t("Ascending")} onClick={() => change({ descending: !view.descending })}>
          {view.descending ? <ArrowDownWideNarrow className="size-4.5" /> : <ArrowUpNarrowWide className="size-4.5" />}
        </IconButton>
      </div>
      {songs.total === 0 && <Empty title={t("No songs match")} text={t("Try another word or format.")} />}
      {!!songs.total && <TrackList key={JSON.stringify(query)} total={songs.total} item={songs.item} need={songs.need} tracks={tracks} detail={detail(view.sort)} />}
    </>
  );
}

function Songs({ search }: { search: string }) {
  return (
    <SongList
      search={search}
      empty={<Empty icon={<FolderPlus strokeWidth={1.5} />} title={t("No songs yet")} text={t("Add the folder where you keep your music.")}><Button look="solid" onClick={() => void addMusicFolder()}>{t("Choose a folder")}</Button></Empty>}
    />
  );
}

const ALBUM_SORTS = [{ id: "title", name: "Title" }, { id: "artist", name: "Artist" }, { id: "year", name: "Year" }, { id: "added", name: "Date added" }] as const;

function Albums({ search }: { search: string }) {
  const version = useLibrary((s) => s.version);
  const [sort, setSort] = useState<(typeof ALBUM_SORTS)[number]["id"]>("title");
  const albums = usePaged(`${sort}|${search}`, version, (offset, limit) => api.albums({ search, sort, offset, limit }));
  return (
    <>
      <div className="mb-4 flex items-center justify-between">
        <span className="text-dim">{albums.total !== null && plural(albums.total, "{n} album", "{n} albums")}</span>
        <Select label={t("Sort by")} value={sort} onChange={setSort} choices={ALBUM_SORTS.map((s) => ({ id: s.id, name: t(s.name) }))} />
      </div>
      {albums.total === 0 && <Empty title={search ? t("No albums match") : t("No albums yet")} />}
      {!!albums.total && <CardGrid total={albums.total} item={albums.item} need={albums.need} render={(a) => <AlbumCard album={a} />} />}
    </>
  );
}

function Artists({ search }: { search: string }) {
  const version = useLibrary((s) => s.version);
  const artists = usePaged(search, version, (offset, limit) => api.artists(search, offset, limit));
  const render = useCallback((a: Parameters<typeof ArtistCard>[0]["artist"]) => <ArtistCard artist={a} />, []);
  if (artists.total === 0) return <Empty title={search ? t("No artists match") : t("No artists yet")} />;
  return artists.total ? <CardGrid total={artists.total} item={artists.item} need={artists.need} render={render} /> : null;
}

function Genres() {
  const version = useLibrary((s) => s.version);
  const genres = useAsync(() => api.genres(), [version]);
  if (genres.data?.length === 0) return <Empty title={t("No genres yet")} text={t("They come from the tags in your files.")} />;
  return (
    <div className="grid grid-cols-[repeat(auto-fill,minmax(190px,1fr))] gap-3">
      {genres.data?.map(([name, count]) => (
        <button key={name} type="button" onClick={() => go({ page: "genre", name })} className="glass lift rounded-lg! px-4 py-4 text-left hover:bg-hover!">
          <span className="block truncate text-[16px] font-semibold">{name}</span>
          <span className="text-[13px] text-dim">{plural(count, "{n} song", "{n} songs")}</span>
        </button>
      ))}
    </div>
  );
}
