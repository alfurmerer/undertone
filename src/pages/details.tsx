// Pages for one album, artist, genre or online collection.

import { Disc3, Download, ExternalLink, Heart, ListMusic, MicVocal, Podcast, Tag } from "lucide-react";
import { type ReactNode, useCallback, useMemo } from "react";
import { AlbumCard, CollectionCard, Shelf } from "@/components/Card";
import { Button, Cover, cx, Empty, IconButton, Loading } from "@/components/base";
import { Hero, joined, PlayButtons } from "@/components/page";
import { StaticTrackList } from "@/components/TrackList";
import { useAsync } from "@/hooks/useAsync";
import { plural, t } from "@/i18n";
import { download, isPlayable } from "@/services/actions";
import { api } from "@/services/api";
import { longDuration } from "@/services/format";
import type { Collection, Track, Tracks } from "@/services/types";
import { sourceName, useLibrary } from "@/stores/library";
import { back, go } from "@/stores/nav";
import { act } from "@/stores/player";
import { openDialog } from "@/stores/ui";
import { SongList } from "./Library";

function FavoriteButton({ on, onClick }: { on: boolean; onClick: () => void }) {
  return (
    <IconButton label={on ? t("Remove from favorites") : t("Add to favorites")} active={on} onClick={onClick}>
      <Heart className={cx("size-5", on && "fill-current")} />
    </IconButton>
  );
}

/** Shows the outcome of a load, whichever it is. */
function Result<T>({ of, label, children }: { of: { data: T | null; error: string | null }; label: string; children: (data: T) => ReactNode }) {
  if (of.data) return <>{children(of.data)}</>;
  if (of.error) return <Empty title={t("This could not be opened")} text={of.error}><Button onClick={back}>{t("Back")}</Button></Empty>;
  return <Loading label={label} />;
}

export function AlbumPage({ id }: { id: number }) {
  const version = useLibrary((s) => s.version);
  const tracks = useMemo<Tracks>(() => ({ type: "query", query: { albumId: id, sort: "album" } }), [id]);
  const loaded = useAsync(async () => {
    const [album, songs] = await Promise.all([api.album(id), api.tracks({ albumId: id, sort: "album", limit: 500 })]);
    return { album, songs: songs.items };
  }, [id, version]);
  return (
    <Result of={loaded} label={t("Loading…")}>
      {({ album, songs }) => {
        const discs = [...new Set(songs.map((x) => x.discNo ?? 1))];
        const artists = new Set(songs.map((x) => x.artist));
        return (
          <>
            <Hero
              cover={<Cover art={album.art} size="l" icon={<Disc3 strokeWidth={1} />} />}
              title={album.title || t("Unknown album")}
              facts={
                <>
                  <button type="button" className="font-semibold text-text hover:underline" onClick={() => go({ page: "artist", id: album.artistId })}>{album.artist}</button>
                  {" · "}
                  {joined(album.year, plural(album.trackCount, "{n} song", "{n} songs"), longDuration(album.durationMs))}
                </>
              }
            >
              <PlayButtons tracks={tracks} />
              <FavoriteButton on={album.favorite} onClick={() => act(api.favoriteItem("album", id, !album.favorite))} />
              <IconButton label={t("Edit details")} onClick={() => openDialog({ type: "tags", tracks: songs })}><Tag className="size-4.5" /></IconButton>
            </Hero>
            {discs.length < 2 ? (
              <StaticTrackList items={songs} tracks={tracks} numbers="track" hideArt hideAlbum />
            ) : (
              discs.map((disc) => (
                <section key={disc} className="mb-6">
                  <h2 className="mb-2 font-semibold text-dim">{t("Disc {n}", { n: disc })}</h2>
                  <StaticTrackList items={songs.filter((x) => (x.discNo ?? 1) === disc)} numbers="track" hideArt hideAlbum />
                </section>
              ))
            )}
            {artists.size === 1 && <MoreBy artistId={album.artistId} name={album.artist} except={id} />}
          </>
        );
      }}
    </Result>
  );
}

function MoreBy({ artistId, name, except }: { artistId: number; name: string; except: number }) {
  const albums = useAsync(() => api.albums({ artistId, sort: "year", offset: 0, limit: 13 }), [artistId]);
  const others = albums.data?.items.filter((a) => a.id !== except) ?? [];
  if (!others.length) return null;
  return <div className="mt-10"><Shelf title={t("More by {artist}", { artist: name })}>{others.map((a) => <AlbumCard key={a.id} album={a} />)}</Shelf></div>;
}

export function ArtistPage({ id }: { id: number }) {
  const version = useLibrary((s) => s.version);
  const tracks = useMemo<Tracks>(() => ({ type: "query", query: { artistId: id, sort: "album" } }), [id]);
  const loaded = useAsync(async () => {
    const [artist, albums, top] = await Promise.all([
      api.artist(id),
      api.albums({ artistId: id, sort: "year", offset: 0, limit: 60 }),
      api.tracks({ artistId: id, sort: "plays", descending: true, limit: 5 }),
    ]);
    return { artist, albums: albums.items, top: top.items };
  }, [id, version]);
  return (
    <Result of={loaded} label={t("Loading…")}>
      {({ artist, albums, top }) => (
        <>
          <Hero
            cover={<Cover art={artist.art} size="l" icon={<MicVocal strokeWidth={1} />} />}
            title={artist.name || t("Unknown artist")}
            facts={joined(plural(artist.albumCount, "{n} album", "{n} albums"), plural(artist.trackCount, "{n} song", "{n} songs"))}
          >
            <PlayButtons tracks={tracks} />
            <FavoriteButton on={artist.favorite} onClick={() => act(api.favoriteItem("artist", id, !artist.favorite))} />
          </Hero>
          {albums.length > 0 && <Shelf title={t("Albums")}>{albums.map((a) => <AlbumCard key={a.id} album={a} />)}</Shelf>}
          {top.some((x) => x.playCount > 0) && artist.trackCount > 5 && (
            <section className="mb-9">
              <h2 className="mb-3 text-xl font-bold">{t("Most played")}</h2>
              <StaticTrackList items={top.filter((x) => x.playCount > 0)} numbers="index" />
            </section>
          )}
          <h2 className="mb-3 text-xl font-bold">{t("Songs")}</h2>
          <SongList base={{ artistId: id }} />
        </>
      )}
    </Result>
  );
}

export function GenrePage({ name }: { name: string }) {
  return (
    <>
      <h1 className="mb-5 text-[28px] font-bold tracking-tight">{name}</h1>
      <SongList base={{ genre: name }} />
    </>
  );
}

const ICONS = { album: Disc3, artist: MicVocal, playlist: ListMusic, podcast: Podcast };

export function CollectionPage({ collection }: { collection: Collection }) {
  const loaded = useAsync(() => api.openCollection(collection), [collection.provider, collection.providerRef]);
  const version = useLibrary((s) => s.version);
  const saved = useAsync(() => api.favoriteLists(), [version]);
  const isFavorite = saved.data?.collections.some((c) => c.provider === collection.provider && c.providerRef === collection.providerRef) ?? false;
  // The page already knows this much, so it can show it while loading.
  const shown = loaded.data?.collection ?? collection;
  const Icon = ICONS[shown.kind];
  const songs = loaded.data?.tracks ?? [];
  const playable = useMemo(() => songs.filter(isPlayable), [songs]);
  const tracks: Tracks = { type: "list", tracks: playable };
  const downloadable = songs.filter((x) => x.downloadable);
  const favorite = useCallback(() => act(api.favoriteCollection(shown, !isFavorite)), [shown, isFavorite]);
  const podcast = shown.kind === "podcast";
  const total = songs.reduce((sum: number, x: Track) => sum + (x.durationMs ?? 0), 0);
  return (
    <>
      <Hero
        cover={<Cover art={shown.art} size="l" icon={<Icon strokeWidth={1} />} />}
        title={shown.title}
        facts={joined(shown.subtitle, shown.year, songs.length > 0 && (podcast ? plural(songs.length, "{n} episode", "{n} episodes") : plural(songs.length, "{n} song", "{n} songs")), total > 0 && longDuration(total), sourceName(shown.provider))}
        text={loaded.data?.description}
      >
        {!podcast ? <PlayButtons tracks={tracks} disabled={!playable.length} /> : <Button look="solid" disabled={!songs.length} onClick={() => act(api.play({ type: "list", tracks: songs.slice(0, 1) }))}>{t("Play latest episode")}</Button>}
        <FavoriteButton on={isFavorite} onClick={favorite} />
        {downloadable.length > 0 && !podcast && (
          <Button look="ghost" icon={<Download className="size-4" />} onClick={() => download(downloadable)}>{t("Download all")}</Button>
        )}
        {shown.pageUrl && <IconButton label={t("Open its web page")} onClick={() => act(api.openPage(shown.pageUrl!))}><ExternalLink className="size-4.5" /></IconButton>}
      </Hero>
      {loaded.error && <Empty title={t("This could not be opened")} text={loaded.error} />}
      {!loaded.data && !loaded.error && <Loading label={t("Asking {source}…", { source: sourceName(shown.provider) })} />}
      {songs.length > 0 && <StaticTrackList items={songs} numbers={podcast ? "none" : "index"} hideAlbum />}
      {loaded.data && !songs.length && !loaded.data.related.length && <Empty title={t("Nothing to play here")} text={t("The source lists no songs that can be played.")} />}
      {!!loaded.data?.related.length && <div className="mt-9"><Shelf title={t("Albums")}>{loaded.data.related.map((c) => <CollectionCard key={c.providerRef} item={c} />)}</Shelf></div>}
    </>
  );
}
