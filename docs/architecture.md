# How Undertone is built

```
 React interface  ──commands──▶  commands/   thin, no logic
        ▲                            │
        └────────events──────────  app.rs    connects the parts
                                     │
      ┌──────────────┬───────────────┼──────────────┬─────────────┐
   player.rs      library/       providers/      search/      downloads/
      │           SQLite          one file       all sources   queue, resume,
   audio/         scanner         per source     in parallel   tags
   engine
```

The rule that matters most: **`audio/` knows nothing about providers.** The
engine receives a `PlayItem` and asks a `StreamResolver` for a `Locator` when it
needs one. A service that changes its API affects one file in `providers/`.

## Playback

| Thread | Work |
| --- | --- |
| `audio-engine` | Commands, queue, crossfade mix, opening the next song early |
| `voice`, one per playing song | Opens and decodes (Symphonia), resamples, changes speed, evens out loudness |
| Audio callback | Reads a lock-free ring buffer, then equalizer, volume and limiter. Never allocates, locks or waits |

Everything runs on 32-bit floats, and each effect is its own type in
`audio/dsp/`. The next song is opened before the current one ends, which is what
makes albums gapless. Once a pause has faded out, the device is suspended, so a
paused player uses no processor time.

## Similar songs

YouTube only allows its own player, which is a web page. `player.rs` treats it as
a second engine: the snapshot says what that player should be doing (`Embed`),
`components/Embed.tsx` makes it so and sends back `Report`s with the play's id.

`player.rs` keeps a *station* after a song played from search: when fewer than
three songs are left, it asks a `Suggester` for ten more. It knows neither where
they come from nor why they fit.

`similar/` is that suggester. It asks the song's own source, the library and
ListenBrainz, gives every answer a closeness from 0 to 1, drops other versions of
the same song, and mixes the artists. When the chosen song has nothing left to
give, the one playing takes over. Only then do songs that merely share a genre
get a chance.

## Data

| What | Where |
| --- | --- |
| Library, playlists, history, saved looks | `%APPDATA%\app.undertone.player\library.db` |
| Settings | `settings.toml` beside it |
| Logs | `logs\` beside it |
| Covers and online results | `%LOCALAPPDATA%\app.undertone.player\cache` |
| Keys | Windows Credential Manager; on phones, the app's private folder |

SQLite runs in WAL mode. Text search uses an FTS5 index, and each way of sorting
has its own index. The schema carries a version number, and migrations run in a
transaction.

`appearance` in the settings belongs to the interface: Rust stores it without
looking inside, apart from the window material, the visualizer frame rate, and
whether the panels float. Each interface keeps its own colors and background under
`appearance.kept` while another one is in use.

## Floating Islands

There is still one window. `system/islands.rs` stretches it over the free part of
the screen and has Windows cut it to the shapes of the panels, which
`layouts/Islands.tsx` measures and sends whenever something opens, moves or
closes. What lies between the panels is not part of the window at all, so the
desktop there can be seen and clicked. The toggle key is a system-wide shortcut
and is only held while this interface is in use.

## Recommended albums

`recommend.rs` asks Apple's public album charts, the Internet Archive and Audius
for albums of each genre, mixes in the library, and stores every row. A row has a
period: the day or the week. The period is part of the random seed and of the
stored row, so a row stays the same until its time is over and then changes by
itself.

## What comes from outside is not trusted

- Every request goes through `net.rs`, with at most eight redirects and a largest
  size for every kind of answer. It never leads into the user's own network. That
  is checked while a name is looked up, so a harmless name that belongs to a
  router is refused as well, also behind a redirect or inside an HLS playlist.
- Only a stream the user typed may be in their own network. It is remembered as
  such and opened as `Locator::Own`. Addresses in imported playlist files are not
  typed, so they only reach the internet.
- Files are read by `read_safely`, which turns a crash in a tag parser into a
  skipped file. Covers have a largest size in pixels and in bytes.
- Names from the web lose everything a file name may not hold before a download
  uses them. `reveal_file` only opens folders the app knows.
- `art://` only answers addresses with this installation's key. The app's own
  pages are told it; a frame of another website cannot learn it.
- The windows show nothing but the app's own pages, under a strict content
  security policy. The one frame it lets in is YouTube's player, which is spoken
  to by messages only: YouTube's own script would run with the app's rights. Android
  web views from before 2020 cannot tell the frame from the app, so YouTube does
  not play there.
- GitHub builds with actions pinned to exact commits.

## Interface

- `pages/` and `layouts/` show things, `stores/` hold state, `services/` talk to
  Rust and hold logic that can be tested without a window.
- Rust sends an event when something changes. Nothing polls.
- Long lists only draw the rows in view and load the rest in pages.
- Covers arrive through the `art://` protocol in three sizes, made once.
- `visualizers/` draws eight styles: five on a 2D canvas and three as WebGL
  shaders. All stop completely when the music does. `scenes.ts` holds the
  backgrounds, shaders that move slowly and at few frames a second.
- Below 700 pixels, `layouts/Phone.tsx` takes over from the sidebar and the player
  bar. [phones.md](phones.md) says what else phones do differently.
- Closing the window destroys the web view and frees its memory. Playback lives
  in Rust, so the music carries on.

## Testing

```
npm test                                          interface logic, translations
cargo test                                        in src-tauri: units, engine, downloads, similar songs
cargo test --test live_providers -- --ignored     real services, needs internet
```

`UNDERTONE_DATA_DIR` moves all data to another folder, and
`UNDERTONE_LOG=undertone_lib=debug` makes the log more detailed.
