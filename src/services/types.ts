// Mirrors of the Rust types that cross the boundary.

export type Availability = "full" | "preview" | "live" | "embedded" | "external" | "unavailable";

export interface Track {
  id: number | null;
  provider: string;
  providerRef: string;
  title: string;
  artist: string;
  album: string;
  albumArtist: string;
  artistId: number | null;
  albumId: number | null;
  genre: string;
  year: number | null;
  trackNo: number | null;
  discNo: number | null;
  durationMs: number | null;
  codec: string;
  bitrateKbps: number | null;
  sampleRate: number | null;
  bitDepth: number | null;
  channels: number | null;
  art: string | null;
  pageUrl: string | null;
  availability: Availability;
  downloadable: boolean;
  license: string | null;
  favorite: boolean;
  inLibrary: boolean;
  playCount: number;
  lastPlayedAt: number | null;
  addedAt: number | null;
}

export type CollectionKind = "album" | "artist" | "playlist" | "podcast";

export interface Collection {
  provider: string;
  providerRef: string;
  kind: CollectionKind;
  title: string;
  subtitle: string;
  art: string | null;
  pageUrl: string | null;
  year: number | null;
  trackCount: number | null;
  genre: string;
}

export interface CollectionDetail {
  collection: Collection;
  description: string;
  tracks: Track[];
  related: Collection[];
}

export interface Page<T> {
  items: T[];
  total: number;
}

export interface Album {
  id: number;
  title: string;
  artist: string;
  artistId: number;
  year: number | null;
  art: string | null;
  trackCount: number;
  durationMs: number;
  favorite: boolean;
}

export interface Artist {
  id: number;
  name: string;
  albumCount: number;
  trackCount: number;
  art: string | null;
  favorite: boolean;
}

export type TrackSort =
  | "title" | "artist" | "album" | "genre" | "year" | "duration" | "added" | "plays" | "lastPlayed" | "random";

export interface TrackQuery {
  search?: string;
  artistId?: number;
  albumId?: number;
  genre?: string;
  codec?: string;
  favorites?: boolean;
  sort?: TrackSort;
  descending?: boolean;
  offset?: number;
  limit?: number;
}

/** A set of tracks, described rather than listed when it could be long. */
export type Tracks =
  | { type: "list"; tracks: Track[] }
  | { type: "ids"; ids: number[] }
  | { type: "query"; query: TrackQuery }
  | { type: "playlist"; id: number }
  | { type: "recent" };

export type RuleField =
  | "title" | "artist" | "album" | "genre" | "format" | "year" | "duration" | "playCount" | "added"
  | "lastPlayed" | "favorite";
export type RuleOp =
  | "is" | "isNot" | "contains" | "notContains" | "atLeast" | "atMost" | "inLast" | "notInLast";

export interface SmartRules {
  matchAll: boolean;
  rules: { field: RuleField; op: RuleOp; value: string }[];
  sort: Exclude<TrackSort, "genre">;
  descending: boolean;
  limit: number;
}

export interface Playlist {
  id: number;
  name: string;
  description: string;
  rules: SmartRules | null;
  trackCount: number;
  durationMs: number;
  covers: string[];
  favorite: boolean;
  updatedAt: number;
}

export type PlaylistEntry = Track & { entryId: number };

export interface StreamInfo {
  codec: string;
  lossless: boolean;
  sampleRate: number;
  channels: number;
  bitDepth: number | null;
  bitrateKbps: number | null;
  durationSecs: number | null;
  seekable: boolean;
}

/** What the source's own player should be doing. */
export interface Embed {
  id: number;
  provider: string;
  providerRef: string;
  playing: boolean;
  /** Goes up with every jump to another position. */
  seeks: number;
}

/** What it says it is doing. */
export type EmbedReport =
  | { type: "now"; state: Snapshot["state"]; secs: number; durationSecs: number | null; byHand: boolean }
  | { type: "finished" }
  | { type: "failed"; message: string };

export type Repeat = "off" | "all" | "one";

export interface Snapshot {
  state: "stopped" | "loading" | "playing" | "paused";
  track: Track | null;
  uid: number | null;
  positionSecs: number;
  atMs: number;
  moving: boolean;
  durationSecs: number | null;
  speed: number;
  volume: number;
  muted: boolean;
  shuffle: boolean;
  repeat: Repeat;
  queueIndex: number | null;
  queueLength: number;
  queueVersion: number;
  /** The song whose likes are being played, if any. */
  similarTo: string | null;
  findingSimilar: boolean;
  info: StreamInfo | null;
  /** Set while the source's own player has the song. */
  embed: Embed | null;
  outputDevice: string | null;
  outputRate: number | null;
}

export type SearchKind =
  | "tracks" | "albums" | "artists" | "playlists" | "genres" | "podcasts" | "stations";

export interface SourceAnswer {
  provider: string;
  results: { tracks: Track[]; collections: Collection[] };
  error: { kind: string; message: string } | null;
}

export interface Shelf {
  title: string;
  provider: string;
  tracks: Track[];
  collections: Collection[];
}

/** A row of the Recommended page. */
export interface Row {
  id: string;
  title: string;
  /** Changes every day rather than every Monday. */
  daily: boolean;
  place: number;
  collections: Collection[];
}

export interface Source {
  id: string;
  name: string;
  description: string;
  homepage: string;
  capabilities: {
    search: SearchKind[];
    playback: "full" | "preview" | "embedded" | "external";
    downloads: boolean;
    discover: boolean;
    albums: boolean;
  };
  credentials: { key: string; label: string }[];
  setupUrl: string | null;
  terms: [name: string, url: string][];
  offline: boolean;
  enabled: boolean;
  configured: boolean;
}

export interface DownloadOption {
  id: string;
  format: string;
  extension: string;
  lossless: boolean;
  bitrateKbps: number | null;
  size: number | null;
}

export interface Download {
  id: number;
  track: Track;
  format: string;
  lossless: boolean;
  status: "queued" | "running" | "paused" | "failed" | "done";
  error: string | null;
  received: number;
  total: number | null;
  path: string | null;
  createdAt: number;
  finishedAt: number | null;
}

export type DownloadNotice =
  | { type: "changed" }
  | { type: "progress"; id: number; received: number; total: number | null; bytesPerSec: number }
  | { type: "finished"; id: number; trackId: number; title: string };

export interface EqBand {
  freq: number;
  gainDb: number;
  q: number;
}

export interface Equalizer {
  enabled: boolean;
  preampDb: number;
  bassDb: number;
  trebleDb: number;
  bands: EqBand[];
}

export interface Settings {
  general: {
    startWithWindows: boolean;
    startInTray: boolean;
    minimizeToTray: boolean;
    closeToTray: boolean;
    restoreSession: boolean;
    libraryDirs: string[];
    watchLibrary: boolean;
    language: string;
  };
  audio: {
    outputDevice: string;
    crossfadeSecs: number;
    replayGain: "off" | "track" | "album";
    replayGainPreampDb: number;
    equalizer: Equalizer;
  };
  downloads: {
    directory: string;
    template: string;
    preferredFormat: "lossless" | "mp3" | "ogg" | "smallest";
    maxConcurrent: number;
    fetchMetadata: boolean;
    embedArtwork: boolean;
  };
  privacy: { localOnly: boolean; savePlayHistory: boolean; saveSearchHistory: boolean; askListeners: boolean };
  appearance: Record<string, unknown>;
}

export interface Preset {
  id: number;
  kind: "look" | "equalizer";
  name: string;
  data: Record<string, unknown>;
}

export interface Startup {
  settings: Settings;
  player: Snapshot;
  presets: Preset[];
  version: string;
  musicDir: string | null;
  platform: string;
  artKey: string;
}

export interface Palette {
  accent: string;
  colors: string[];
}

export interface Stats {
  plays: number;
  msPlayed: number;
  /** Listening time in the same number of days before. */
  msBefore: number;
  songs: number;
  artists: number;
  topArtists: [string, number][];
  topAlbums: { id: number; title: string; artist: string; art: string | null; plays: number }[];
  topGenres: [string, number][];
  topTracks: Track[];
  /** Plays of each of `topTracks` in this time. */
  topPlays: number[];
  /** Milliseconds per day, oldest first. */
  daily: number[];
  /** Milliseconds per hour of the day. */
  hours: number[];
  streak: number;
}

export interface TagEdit {
  title?: string;
  artist?: string;
  album?: string;
  albumArtist?: string;
  genre?: string;
  releaseDate?: string;
  trackNo?: number;
  discNo?: number;
}

export type CoverChoice =
  | { type: "keep" }
  | { type: "remove" }
  | { type: "file"; path: string }
  | { type: "web"; url: string };

export interface TagMatch {
  title: string;
  artist: string;
  album: string;
  albumArtist: string;
  releaseDate: string;
  trackNo: number | null;
  discNo: number | null;
  genre: string;
  durationMs: number | null;
  score: number;
  coverUrl: string;
}
