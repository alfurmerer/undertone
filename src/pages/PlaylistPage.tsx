import { Ellipsis, Heart, ListMusic, Pencil, Sparkles } from "lucide-react";
import { useMemo } from "react";
import { Button, CoverGrid, cx, Empty, IconButton, Loading } from "@/components/base";
import { Hero, joined, PlayButtons } from "@/components/page";
import { TrackList } from "@/components/TrackList";
import { useAsync } from "@/hooks/useAsync";
import { usePaged } from "@/hooks/usePaged";
import { plural, t } from "@/i18n";
import { playlistMenu } from "@/services/actions";
import { api } from "@/services/api";
import { longDuration } from "@/services/format";
import type { Tracks } from "@/services/types";
import { useLibrary } from "@/stores/library";
import { go } from "@/stores/nav";
import { act } from "@/stores/player";
import { openDialog, openMenuBelow } from "@/stores/ui";

export default function PlaylistPage({ id }: { id: number }) {
  const version = useLibrary((s) => s.version);
  const loaded = useAsync(() => api.playlist(id), [id, version]);
  const songs = usePaged(`playlist${id}`, version, (offset, limit) => api.playlistEntries(id, offset, limit));
  const tracks = useMemo<Tracks>(() => ({ type: "playlist", id }), [id]);
  const p = loaded.data;
  if (loaded.error && !p) return <Empty title={t("This playlist is gone")}><Button onClick={() => go({ page: "playlists" })}>{t("All playlists")}</Button></Empty>;
  if (!p) return <Loading label={t("Loading…")} />;
  const manual = !p.rules;
  return (
    <>
      <Hero
        cover={<CoverGrid covers={p.covers} icon={p.rules ? <Sparkles strokeWidth={1} /> : <ListMusic strokeWidth={1} />} />}
        title={p.name}
        facts={joined(p.rules && t("Smart playlist"), plural(p.trackCount, "{n} song", "{n} songs"), p.durationMs > 0 && longDuration(p.durationMs))}
        text={p.description}
      >
        <PlayButtons tracks={tracks} disabled={!p.trackCount} />
        <IconButton label={p.favorite ? t("Remove from favorites") : t("Add to favorites")} active={p.favorite} onClick={() => act(api.favoriteItem("playlist", id, !p.favorite))}>
          <Heart className={cx("size-5", p.favorite && "fill-current")} />
        </IconButton>
        <IconButton label={t("Edit playlist")} onClick={() => openDialog({ type: "playlist", playlist: p })}><Pencil className="size-4.5" /></IconButton>
        <IconButton label={t("More")} onClick={(e) => openMenuBelow(e.currentTarget, playlistMenu(p))}><Ellipsis className="size-5" /></IconButton>
      </Hero>
      {songs.total === 0 && (
        <Empty
          title={manual ? t("This playlist is empty") : t("No song matches these rules yet")}
          text={manual ? t("Right-click any song and choose “Add to playlist”.") : t("It fills itself as your library changes.")}
        />
      )}
      {!!songs.total && (
        <TrackList
          total={songs.total}
          item={songs.item}
          need={songs.need}
          tracks={tracks}
          numbers="index"
          onReorder={manual ? (from, to) => act(api.moveInPlaylist(id, from, to)) : undefined}
          onRemove={
            manual
              ? (rows) => {
                  const entries = rows.map((i) => songs.item(i)?.entryId).filter((x) => x !== undefined);
                  act(api.removeFromPlaylist(id, entries));
                }
              : undefined
          }
        />
      )}
    </>
  );
}
