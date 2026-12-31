// Every call the UI makes to the Rust side, in one typed place.

import { Channel, invoke } from "@tauri-apps/api/core";
import type {
  Album, Artist, Collection, CollectionDetail, CoverChoice, Download, DownloadOption, EmbedReport, Palette, Page, Playlist,
  PlaylistEntry, Preset, Repeat, Row, SearchKind, Settings, Shelf, SmartRules, Snapshot, Source, SourceAnswer, Startup,
  Stats, TagEdit, TagMatch, Track, TrackQuery, Tracks,
} from "./types";

export interface AppError {
  kind: string;
  message: string;
}

/** A sentence to show, whatever was thrown. */
export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && "message" in e) return String(e.message);
  return "Something went wrong.";
}

function channel<T>(onMessage: (message: T) => void): Channel<T> {
  const c = new Channel<T>();
  c.onmessage = onMessage;
  return c;
}

export const api = {
  startup: () => invoke<Startup>("startup"),
  windowReady: () => invoke<void>("window_ready"),
  patchSettings: (patch: object) => invoke<Settings>("patch_settings", { patch }),
  savePreset: (kind: Preset["kind"], name: string, data: object) =>
    invoke<Preset[]>("save_preset", { kind, name, data }),
  deletePreset: (id: number) => invoke<Preset[]>("delete_preset", { id }),
  openMainWindow: () => invoke<void>("open_main_window"),
  toggleMiniPlayer: () => invoke<void>("toggle_mini_player"),
  layoutMiniPlayer: (width: number, height: number, glass: boolean, onTop: boolean) =>
    invoke<void>("layout_mini_player", { width, height, glass, onTop }),
  /** Left, top, width, height and corner radius of each part to be seen. */
  shapeIslands: (shapes: number[][]) => invoke<void>("shape_islands", { shapes }),
  holdToggleKey: (key: string) => invoke<void>("hold_toggle_key", { key }),
  storage: () => invoke<{ database: number; artwork: number; songs: number; folder: string }>("storage"),
  clearCache: () => invoke<void>("clear_cache"),
  clearPlayHistory: () => invoke<void>("clear_play_history"),
  clearSearchHistory: () => invoke<void>("clear_search_history"),
  tidyDatabase: () => invoke<void>("tidy_database"),

  play: (tracks: Tracks, start = 0, shuffle?: boolean) => invoke<void>("play", { tracks, start, shuffle }),
  playSimilar: (track: Track) => invoke<void>("play_similar", { track }),
  enqueue: (tracks: Tracks, next: boolean) => invoke<number>("enqueue", { tracks, next }),
  queuePage: (offset: number, limit: number) =>
    invoke<{ uid: number; track: Track }[]>("queue_page", { offset, limit }),
  queuePlay: (uid: number) => invoke<void>("queue_play", { uid }),
  queueRemove: (uid: number) => invoke<void>("queue_remove", { uid }),
  queueMove: (from: number, to: number) => invoke<void>("queue_move", { from, to }),
  queueClear: () => invoke<void>("queue_clear"),
  snapshot: () => invoke<Snapshot>("player_snapshot"),
  embedReport: (id: number, report: EmbedReport) => invoke<void>("embed_report", { id, report }),
  embedStage: (on: boolean) => invoke<void>("embed_stage", { on }),
  toggle: () => invoke<void>("toggle"),
  next: () => invoke<void>("next"),
  previous: () => invoke<void>("previous"),
  seek: (secs: number) => invoke<void>("seek", { secs }),
  seekBy: (secs: number) => invoke<void>("seek_by", { secs }),
  setVolume: (volume: number) => invoke<void>("set_volume", { volume }),
  changeVolume: (delta: number) => invoke<void>("change_volume", { delta }),
  setMuted: (muted: boolean) => invoke<void>("set_muted", { muted }),
  setSpeed: (speed: number) => invoke<void>("set_speed", { speed }),
  setShuffle: (on: boolean) => invoke<void>("set_shuffle", { on }),
  setRepeat: (repeat: Repeat) => invoke<void>("set_repeat", { repeat }),
  outputDevices: () => invoke<{ id: string; name: string; isDefault: boolean }[]>("output_devices"),
  visualizerStart: (onFrame: (frame: ArrayBuffer | number[]) => void) =>
    invoke<number>("visualizer_start", { frames: channel(onFrame) }),
  visualizerStop: (id: number) => invoke<void>("visualizer_stop", { id }),

  tracks: (query: TrackQuery) => invoke<Page<Track>>("library_tracks", { query }),
  albums: (q: { search?: string; artistId?: number; sort?: string; offset: number; limit: number }) =>
    invoke<Page<Album>>("library_albums", {
      search: q.search ?? "", artistId: q.artistId ?? null, sort: q.sort ?? "title", offset: q.offset, limit: q.limit,
    }),
  artists: (search: string, offset: number, limit: number) =>
    invoke<Page<Artist>>("library_artists", { search, offset, limit }),
  picks: (day: number, limit: number) => invoke<Album[]>("library_picks", { day, limit }),
  topArtists: (limit: number) => invoke<Artist[]>("library_top_artists", { limit }),
  album: (id: number) => invoke<Album>("library_album", { id }),
  artist: (id: number) => invoke<Artist>("library_artist", { id }),
  genres: () => invoke<[string, number][]>("library_genres"),
  duplicates: () => invoke<Track[][]>("library_duplicates"),
  /** `days` counts back from today on the listener's calendar; 0 means ever. */
  stats: (days: number) => invoke<Stats>("library_stats", { days, offset: -new Date().getTimezoneOffset() }),
  recent: (offset: number, limit: number) => invoke<Page<Track>>("recently_played", { offset, limit }),
  scan: () => invoke<void>("scan_library"),
  cancelScan: () => invoke<void>("cancel_scan"),
  importPaths: (paths: string[]) => invoke<number[]>("import_paths", { paths }),
  favoriteTrack: (track: Track, on: boolean) => invoke<number>("favorite_track", { track, on }),
  favoriteItem: (kind: "album" | "artist" | "playlist", id: number, on: boolean) =>
    invoke<void>("favorite_item", { kind, id, on }),
  favoriteCollection: (collection: Collection, on: boolean) =>
    invoke<void>("favorite_collection", { collection, on }),
  favoriteLists: () =>
    invoke<{ albums: Album[]; artists: Artist[]; collections: Collection[] }>("favorite_lists"),
  palette: (art: string) => invoke<Palette>("cover_palette", { art }),
  lyrics: (id: number) => invoke<string | null>("track_lyrics", { id }),
  editTags: (ids: number[], edit: TagEdit, cover: CoverChoice) => invoke<void>("edit_tags", { ids, edit, cover }),
  lookupTags: (title: string, artist: string) => invoke<TagMatch[]>("lookup_tags", { title, artist }),
  phoneMusic: () => invoke<void>("phone_music"),
  /** Bars and keys of the phone itself follow the theme. */
  phoneTheme: (light: boolean) => invoke<void>("phone_theme", { light }),
  reveal: (target: { path?: string; id?: number }) =>
    invoke<void>("reveal_file", { path: target.path ?? null, id: target.id ?? null }),
  countTracks: (tracks: Tracks) => invoke<number>("count_tracks", { tracks }),

  playlists: () => invoke<Playlist[]>("playlist_list"),
  playlist: (id: number) => invoke<Playlist>("playlist_get", { id }),
  playlistEntries: (id: number, offset: number, limit: number) =>
    invoke<Page<PlaylistEntry>>("playlist_entries", { id, offset, limit }),
  createPlaylist: (p: { name: string; description?: string; rules?: SmartRules | null; tracks?: Tracks }) =>
    invoke<number>("playlist_create", {
      name: p.name, description: p.description ?? "", rules: p.rules ?? null, tracks: p.tracks ?? null,
    }),
  updatePlaylist: (id: number, name: string, description: string, rules: SmartRules | null) =>
    invoke<void>("playlist_update", { id, name, description, rules }),
  deletePlaylist: (id: number) => invoke<void>("playlist_delete", { id }),
  duplicatePlaylist: (id: number) => invoke<number>("playlist_duplicate", { id }),
  addToPlaylist: (id: number, tracks: Tracks) => invoke<number>("playlist_add", { id, tracks }),
  removeFromPlaylist: (id: number, entryIds: number[]) => invoke<void>("playlist_remove", { id, entryIds }),
  moveInPlaylist: (id: number, from: number, to: number) => invoke<void>("playlist_move", { id, from, to }),
  exportPlaylist: (id: number, path: string) => invoke<number>("playlist_export", { id, path }),
  importPlaylist: (path: string) =>
    invoke<{ playlistId: number; name: string; added: number; missing: string[] }>("playlist_import", { path }),

  search: (
    query: { text: string; kind: SearchKind; providers?: string[]; limit: number },
    onAnswer: (answer: SourceAnswer) => void,
  ) => invoke<void>("search", { query, answers: channel(onAnswer) }),
  discover: (onShelves: (shelves: Shelf[]) => void) => invoke<void>("discover", { shelves: channel(onShelves) }),
  recommended: (day: number, count: number, again: string | null, onRow: (row: Row) => void) =>
    invoke<void>("recommended", { day, count, again, rows: channel(onRow) }),
  openCollection: (collection: Collection) => invoke<CollectionDetail>("open_collection", { collection }),
  rememberSearch: (text: string) => invoke<void>("remember_search", { text }),
  searchHistory: () => invoke<string[]>("search_history"),
  sources: () => invoke<Source[]>("source_list"),
  enableSource: (id: string, enabled: boolean) => invoke<void>("source_enable", { id, enabled }),
  setCredential: (id: string, field: string, value: string) =>
    invoke<void>("source_credential", { id, field, value }),
  downloadOptions: (track: Track) => invoke<DownloadOption[]>("download_options", { track }),
  addStream: (address: string, name: string) => invoke<Track>("add_stream", { address, name }),
  openPage: (url: string) => invoke<void>("open_page", { url }),

  download: (tracks: Track[], optionId?: string) =>
    invoke<number>("download_add", { tracks, optionId: optionId ?? null }),
  downloads: (finished: boolean, offset: number, limit: number) =>
    invoke<Page<Download>>("download_list", { finished, offset, limit }),
  pauseDownload: (id: number) => invoke<void>("download_pause", { id }),
  resumeDownload: (id: number) => invoke<void>("download_resume", { id }),
  removeDownload: (id: number) => invoke<void>("download_remove", { id }),
  pauseDownloads: () => invoke<void>("download_pause_all"),
  resumeDownloads: () => invoke<void>("download_resume_all"),
  clearDownloadHistory: () => invoke<void>("download_clear_history"),
  downloadDirectory: () => invoke<string>("download_directory"),
};
