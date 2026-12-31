// Things that can be done to music, shared by menus, buttons and shortcuts.

import { open, save } from "@tauri-apps/plugin-dialog";
import {
  AudioLines, CopyPlus, Disc3, Download, ExternalLink, FolderOpen, Heart, HeartOff, ListEnd, ListPlus, ListStart,
  ListX, MicVocal, Pencil, Play, Plus, Shuffle, Trash2,
} from "lucide-react";
import { plural, t } from "@/i18n";
import { useLibrary } from "@/stores/library";
import { go } from "@/stores/nav";
import { act, playTracks } from "@/stores/player";
import { type MenuEntry, openDialog, toast } from "@/stores/ui";
import { isMobile, patchSettings, useSettings } from "@/stores/settings";
import { api, errorText } from "./api";
import type { Collection, Playlist, Track, Tracks } from "./types";

export const isPlayable = (track: Track) =>
  track.availability === "full" || track.availability === "preview" || track.availability === "live";

export const sameTrack = (a: Track | null, b: Track | null) =>
  !!a && !!b && a.provider === b.provider && a.providerRef === b.providerRef;

/** Plays a row, or opens its page when the source allows nothing else. What
 * follows is the rest of the list, or with `similar` songs that go with it. */
export function playRow(track: Track, tracks: Tracks, index: number, similar = false): void {
  if (isPlayable(track)) similar ? act(api.playSimilar(track)) : playTracks(tracks, index);
  else if (track.pageUrl) act(api.openPage(track.pageUrl));
  else toast(t("This song is not available any more."), "error");
}

export function enqueue(tracks: Tracks, next: boolean): void {
  api.enqueue(tracks, next).then(
    (n) => toast(plural(n, next ? "{n} song will play next." : "{n} song added to the queue.", next ? "{n} songs will play next." : "{n} songs added to the queue.")),
    (e) => toast(errorText(e), "error"),
  );
}

export function toggleFavorite(track: Track): void {
  act(api.favoriteTrack(track, !track.favorite));
}

export function download(tracks: Track[], optionId?: string): void {
  api.download(tracks, optionId).then(
    (n) =>
      toast(n ? plural(n, "{n} song added to downloads.", "{n} songs added to downloads.") : t("Already in your downloads."), "info", {
        label: t("Show"),
        run: () => go({ page: "downloads" }),
      }),
    (e) => toast(errorText(e), "error"),
  );
}

function addTo(playlist: Playlist, tracks: Tracks): void {
  api.addToPlaylist(playlist.id, tracks).then(
    (n) => toast(plural(n, "{n} song added to {name}.", "{n} songs added to {name}.").replace("{name}", playlist.name)),
    (e) => toast(errorText(e), "error"),
  );
}

export function playlistChoices(tracks: Tracks): MenuEntry {
  const playlists = useLibrary.getState().playlists.filter((p) => !p.rules);
  return {
    label: t("Add to playlist"),
    icon: <ListPlus />,
    items: [
      { label: t("New playlist"), icon: <Plus />, run: () => openDialog({ type: "playlist", tracks }) },
      ...playlists.slice(0, 40).map((p) => ({ label: p.name, run: () => addTo(p, tracks) })),
    ],
  };
}

interface MenuContext {
  /** What "play" should play: usually the whole list. */
  tracks: Tracks;
  index: number;
  /** Follow the song with similar ones instead of the rest of the list. */
  similar?: boolean;
  remove?: () => void;
}

/** The menu for one or more selected tracks. */
export function trackMenu(selected: Track[], context: MenuContext): MenuEntry[] {
  const [track] = selected;
  if (!track) return [];
  const many = selected.length > 1;
  const playable = selected.filter(isPlayable);
  const set: Tracks = { type: "list", tracks: playable };
  const local = selected.filter((x) => x.provider === "local");
  const downloadable = selected.filter((x) => x.downloadable);
  return [
    playable.length > 0 && {
      label: t("Play"),
      icon: <Play />,
      run: () => (many ? playTracks(set) : playRow(track, context.tracks, context.index, context.similar)),
    },
    playable.length > 0 && { label: t("Play next"), icon: <ListStart />, run: () => enqueue(set, true) },
    playable.length > 0 && { label: t("Add to queue"), icon: <ListEnd />, run: () => enqueue(set, false) },
    playlistChoices({ type: "list", tracks: selected }),
    !many && {
      label: track.favorite ? t("Remove from favorites") : t("Add to favorites"),
      icon: track.favorite ? <HeartOff /> : <Heart />,
      run: () => toggleFavorite(track),
    },
    "line",
    !many && track.albumId && { label: t("Go to album"), icon: <Disc3 />, run: () => go({ page: "album", id: track.albumId! }) },
    !many && track.artistId && track.provider === "local" && {
      label: t("Go to artist"),
      icon: <MicVocal />,
      run: () => go({ page: "artist", id: track.artistId! }),
    },
    !many && track.artist && track.provider !== "local" && track.availability !== "live" && {
      label: t("More by {artist}", { artist: track.artist }),
      icon: <MicVocal />,
      run: () => go({ page: "search", query: track.artist, kind: "tracks" }),
    },
    !many && track.pageUrl && {
      label: t("Open its web page"),
      icon: <ExternalLink />,
      run: () => act(api.openPage(track.pageUrl!)),
    },
    downloadable.length > 0 && {
      label: many ? t("Download {n} songs", { n: downloadable.length }) : t("Download…"),
      icon: <Download />,
      run: () => (many ? download(downloadable) : openDialog({ type: "download", track })),
    },
    local.length > 0 && {
      label: many ? t("Edit {n} songs", { n: local.length }) : t("Edit details"),
      icon: <Pencil />,
      run: () => openDialog({ type: "tags", tracks: local }),
    },
    !many && !isMobile() && track.provider === "local" && {
      label: t("Show in folder"),
      icon: <FolderOpen />,
      run: () => act(api.reveal({ id: track.id! })),
    },
    context.remove && "line",
    context.remove && { label: t("Remove from playlist"), icon: <ListX />, run: context.remove },
  ];
}

/** The menu for an album, artist or anything else that holds tracks. */
export function groupMenu(tracks: Tracks, more: MenuEntry[] = []): MenuEntry[] {
  return [
    { label: t("Play"), icon: <Play />, run: () => playTracks(tracks, 0, false) },
    { label: t("Shuffle"), icon: <Shuffle />, run: () => playTracks(tracks, 0, true) },
    { label: t("Play next"), icon: <ListStart />, run: () => enqueue(tracks, true) },
    { label: t("Add to queue"), icon: <ListEnd />, run: () => enqueue(tracks, false) },
    playlistChoices(tracks),
    more.length > 0 && "line",
    ...more,
  ];
}

export function playlistMenu(p: Playlist): MenuEntry[] {
  return groupMenu({ type: "playlist", id: p.id }, [
    {
      label: p.favorite ? t("Remove from favorites") : t("Add to favorites"),
      icon: p.favorite ? <HeartOff /> : <Heart />,
      run: () => act(api.favoriteItem("playlist", p.id, !p.favorite)),
    },
    { label: t("Edit playlist"), icon: <Pencil />, run: () => openDialog({ type: "playlist", playlist: p }) },
    { label: t("Duplicate"), icon: <CopyPlus />, run: () => act(api.duplicatePlaylist(p.id)) },
    !isMobile() && { label: t("Export…"), icon: <AudioLines />, run: () => void exportPlaylist(p) },
    {
      label: t("Delete playlist"),
      icon: <Trash2 />,
      danger: true,
      run: () =>
        openDialog({
          type: "confirm",
          title: t("Delete {name}?", { name: p.name }),
          text: t("The songs stay in your library. The playlist itself cannot be brought back."),
          action: t("Delete playlist"),
          danger: true,
          run: () => {
            act(api.deletePlaylist(p.id));
            go({ page: "playlists" });
          },
        }),
    },
  ]);
}

async function exportPlaylist(p: Playlist): Promise<void> {
  const path = await save({
    defaultPath: `${p.name.replace(/[<>:"/\\|?*]/g, "_")}.m3u8`,
    filters: [
      { name: t("Playlist for other players"), extensions: ["m3u8"] },
      { name: t("XSPF playlist"), extensions: ["xspf"] },
    ],
  });
  if (!path) return;
  api.exportPlaylist(p.id, path).then(
    (n) => toast(plural(n, "Exported {n} song.", "Exported {n} songs.")),
    (e) => toast(errorText(e), "error"),
  );
}

export async function importPlaylist(): Promise<void> {
  const path = await open({
    multiple: false,
    filters: [{ name: t("Playlists"), extensions: ["m3u8", "m3u", "pls", "xspf"] }],
  });
  if (typeof path !== "string") return;
  try {
    const report = await api.importPlaylist(path);
    go({ page: "playlist", id: report.playlistId });
    if (report.missing.length) {
      toast(t("Imported {n} songs. {m} were not found in your library.", { n: report.added, m: report.missing.length }), "error");
    } else {
      toast(plural(report.added, "Imported {n} song.", "Imported {n} songs."));
    }
  } catch (e) {
    toast(errorText(e), "error");
  }
}

export async function addMusicFolder(): Promise<void> {
  // A phone has one place for music, and asks before an app may look there.
  if (isMobile()) return act(api.phoneMusic());
  const { settings, musicDir } = useSettings.getState();
  const chosen = await open({ directory: true, multiple: true, defaultPath: musicDir ?? undefined });
  const folders = Array.isArray(chosen) ? chosen : chosen ? [chosen] : [];
  if (folders.length) addFolders(folders, settings.general.libraryDirs);
}

export function addFolders(folders: string[], existing: string[]): void {
  const added = folders.filter((f) => !existing.includes(f));
  if (added.length) patchSettings({ general: { libraryDirs: [...existing, ...added] } }, 0);
}

export function openCollection(collection: Collection): void {
  if (collection.provider !== "local") return go({ page: "collection", collection });
  const id = Number(collection.providerRef);
  go(collection.kind === "podcast" ? { page: "library" } : { page: collection.kind, id });
}
