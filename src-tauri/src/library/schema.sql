CREATE TABLE artists (
    id       INTEGER PRIMARY KEY,
    name     TEXT NOT NULL,
    name_key TEXT NOT NULL UNIQUE
);

CREATE TABLE albums (
    id        INTEGER PRIMARY KEY,
    title     TEXT NOT NULL,
    title_key TEXT NOT NULL,
    artist_id INTEGER NOT NULL REFERENCES artists(id) ON DELETE CASCADE,
    year      INTEGER,
    art       TEXT,
    UNIQUE (title_key, artist_id)
);
CREATE INDEX albums_artist ON albums(artist_id);

-- Local files and any online track the user has played, saved or queued.
-- Artist and album names are repeated here so long lists need no joins.
CREATE TABLE tracks (
    id             INTEGER PRIMARY KEY,
    provider       TEXT NOT NULL,
    provider_ref   TEXT NOT NULL,
    in_library     INTEGER NOT NULL DEFAULT 0,
    title          TEXT NOT NULL,
    artist         TEXT NOT NULL DEFAULT '',
    album          TEXT NOT NULL DEFAULT '',
    album_artist   TEXT NOT NULL DEFAULT '',
    artist_id      INTEGER REFERENCES artists(id) ON DELETE SET NULL,
    album_id       INTEGER REFERENCES albums(id) ON DELETE SET NULL,
    genre          TEXT NOT NULL DEFAULT '',
    year           INTEGER,
    track_no       INTEGER,
    disc_no        INTEGER,
    duration_ms    INTEGER,
    codec          TEXT NOT NULL DEFAULT '',
    bitrate_kbps   INTEGER,
    sample_rate    INTEGER,
    bit_depth      INTEGER,
    channels       INTEGER,
    file_size      INTEGER,
    file_mtime     INTEGER,
    art            TEXT,
    page_url       TEXT,
    availability   TEXT NOT NULL DEFAULT 'full',
    downloadable   INTEGER NOT NULL DEFAULT 0,
    license        TEXT,
    rg_track_gain  REAL,
    rg_track_peak  REAL,
    rg_album_gain  REAL,
    rg_album_peak  REAL,
    play_count     INTEGER NOT NULL DEFAULT 0,
    last_played_at INTEGER,
    added_at       INTEGER NOT NULL,
    UNIQUE (provider, provider_ref)
);
CREATE INDEX tracks_by_artist ON tracks(in_library, artist COLLATE NOCASE, album COLLATE NOCASE, disc_no, track_no);
CREATE INDEX tracks_by_title  ON tracks(in_library, title COLLATE NOCASE);
CREATE INDEX tracks_by_album  ON tracks(in_library, album COLLATE NOCASE, disc_no, track_no);
CREATE INDEX tracks_by_added  ON tracks(in_library, added_at);
CREATE INDEX tracks_by_plays  ON tracks(in_library, play_count);
CREATE INDEX tracks_by_genre  ON tracks(in_library, genre COLLATE NOCASE);
CREATE INDEX tracks_album_id  ON tracks(album_id, disc_no, track_no);
CREATE INDEX tracks_artist_id ON tracks(artist_id);

CREATE VIRTUAL TABLE tracks_fts USING fts5(
    title, artist, album, album_artist, genre,
    content = 'tracks', content_rowid = 'id',
    tokenize = 'unicode61 remove_diacritics 2', prefix = '2 3'
);
CREATE TRIGGER tracks_fts_insert AFTER INSERT ON tracks BEGIN
    INSERT INTO tracks_fts(rowid, title, artist, album, album_artist, genre)
    VALUES (new.id, new.title, new.artist, new.album, new.album_artist, new.genre);
END;
CREATE TRIGGER tracks_fts_delete AFTER DELETE ON tracks BEGIN
    INSERT INTO tracks_fts(tracks_fts, rowid, title, artist, album, album_artist, genre)
    VALUES ('delete', old.id, old.title, old.artist, old.album, old.album_artist, old.genre);
END;
CREATE TRIGGER tracks_fts_update AFTER UPDATE OF title, artist, album, album_artist, genre ON tracks BEGIN
    INSERT INTO tracks_fts(tracks_fts, rowid, title, artist, album, album_artist, genre)
    VALUES ('delete', old.id, old.title, old.artist, old.album, old.album_artist, old.genre);
    INSERT INTO tracks_fts(rowid, title, artist, album, album_artist, genre)
    VALUES (new.id, new.title, new.artist, new.album, new.album_artist, new.genre);
END;

CREATE TABLE playlists (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    rules       TEXT,               -- JSON; set for smart playlists only
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);

CREATE TABLE playlist_tracks (
    id          INTEGER PRIMARY KEY,
    playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    track_id    INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
    position    INTEGER NOT NULL,
    added_at    INTEGER NOT NULL
);
CREATE INDEX playlist_tracks_order ON playlist_tracks(playlist_id, position);
CREATE INDEX playlist_tracks_track ON playlist_tracks(track_id);

-- item_key is a database id for local items, or `provider:ref` for online
-- collections, whose details are kept in payload.
CREATE TABLE favorites (
    kind     TEXT NOT NULL CHECK (kind IN ('track', 'album', 'artist', 'playlist', 'collection')),
    item_key TEXT NOT NULL,
    payload  TEXT,
    added_at INTEGER NOT NULL,
    PRIMARY KEY (kind, item_key)
) WITHOUT ROWID;

CREATE TABLE play_history (
    id        INTEGER PRIMARY KEY,
    track_id  INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
    played_at INTEGER NOT NULL,
    ms_played INTEGER NOT NULL
);
CREATE INDEX play_history_time  ON play_history(played_at);
CREATE INDEX play_history_track ON play_history(track_id);

CREATE TABLE downloads (
    id          INTEGER PRIMARY KEY,
    track       TEXT NOT NULL,      -- JSON snapshot of the track
    option_id   TEXT,               -- a format the user picked, else by preference
    format      TEXT NOT NULL DEFAULT '',
    lossless    INTEGER NOT NULL DEFAULT 0,
    status      TEXT NOT NULL,
    error       TEXT,
    received    INTEGER NOT NULL DEFAULT 0,
    total       INTEGER,
    etag        TEXT,
    path        TEXT,
    created_at  INTEGER NOT NULL,
    finished_at INTEGER
);
CREATE INDEX downloads_status ON downloads(status);

CREATE TABLE provider_configs (
    id      TEXT PRIMARY KEY,
    enabled INTEGER NOT NULL
) WITHOUT ROWID;

-- Session state and small values: queue, volume, window placement.
CREATE TABLE app_state (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;

-- Saved looks and equalizer profiles.
CREATE TABLE presets (
    id         INTEGER PRIMARY KEY,
    kind       TEXT NOT NULL CHECK (kind IN ('look', 'equalizer')),
    name       TEXT NOT NULL,
    data       TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    UNIQUE (kind, name)
);

CREATE TABLE search_history (
    query   TEXT PRIMARY KEY,
    used_at INTEGER NOT NULL
) WITHOUT ROWID;

CREATE TABLE palettes (
    art    TEXT PRIMARY KEY,
    colors TEXT NOT NULL
) WITHOUT ROWID;
