# Music sources

Every source uses an official, public API and only does what its terms allow.
Undertone never works around DRM or access limits.

| Source | Plays | Downloads | Needs |
| --- | --- | --- | --- |
| Your library | Full songs | – | Nothing |
| Audius | Full songs | When the artist allows it | Nothing |
| Internet Archive | Full songs | When openly licensed | Nothing |
| iTunes previews | 30-second previews, marked "Preview" | No | Nothing |
| Podcasts | Full episodes | Yes, from the publisher | Nothing |
| Radio Browser | Live radio | No | Nothing |
| Stream addresses | Whatever you add | No | Nothing |
| Jamendo | Full songs | When the artist allows it | A free client ID |
| SoundCloud | What SoundCloud lets apps stream | No | A client ID and secret |
| YouTube Music | Opens in your browser | No | An API key |

Turn sources on and off in **Settings › Sources**. Keys go there too. They are
kept in Windows Credential Manager, or in the app's private folder on a phone,
never in the settings file or the logs.

## Getting keys

### Jamendo

1. Sign up at <https://devportal.jamendo.com> and create an application.
2. Copy its **Client ID** into Settings › Sources › Jamendo.

### SoundCloud

1. Register an app as described at
   <https://developers.soundcloud.com/docs/api/register-app>. SoundCloud
   decides who gets access.
2. Copy the **Client ID** and **Client secret** into Settings › Sources › SoundCloud.

### YouTube Music

YouTube has no API for playing its audio in another app, so Undertone can only
search it and open the result in your browser.

1. In the [Google Cloud console](https://console.cloud.google.com), create a
   project and turn on **YouTube Data API v3**.
2. Create an **API key** and, under its restrictions, allow only that API.
3. Copy it into Settings › Sources › YouTube Music.

The free daily quota covers roughly a hundred searches.

## Recommended albums

| Row | Comes from | Changes |
| --- | --- | --- |
| Popular right now | Apple's public album charts | Every day |
| Genres | Apple's charts, the Internet Archive and Audius | Some daily, some weekly |
| From your library | Your own albums | Every day |

Albums marked "Preview" play 30-second excerpts, because Apple offers no more.
**Full albums only** hides them.

## Similar songs

Play a song from search and songs that go with it follow, for as long as you
listen. Songs you add to the queue yourself go first. Albums, playlists and other
lists still play in their own order.

| The song comes from | What goes with it is decided by |
| --- | --- |
| Audius, SoundCloud, Jamendo | The source's own list of related songs |
| Internet Archive | Recordings by the same performer or on the same subjects |
| Your library, iTunes previews | [ListenBrainz](https://listenbrainz.org), an open record of what people play together, then artist, genre and year |

Songs that play in full come first. After a full song, 30-second previews are
used only when it is known what fits, but nothing you have does. Other versions of
the same song are left out.

ListenBrainz needs no key. It receives the title and artist of the song, nothing
else. Turn it off in **Settings › Privacy**, and your library and the sources are
used alone. In local-only mode, similar songs come from your own files.

## What is not included

- **Bandcamp** has no public API for searching or streaming. Albums you buy
  there work as local files.
- **Spotify, Apple Music, Tidal, Qobuz, Deezer** do not let other apps play
  their full catalogue outside their own protected players.

## Adding a source

1. Write `src-tauri/src/providers/<name>.rs` with a `ProviderInfo` and an
   implementation of the `Provider` trait in `traits.rs`. Only `info`, `search`
   and `resolve` are required.
2. List it in `Registry::new` in `providers/mod.rs`.

A source that can say which of its songs go together also implements `similar`,
and returns `true` from `knows_similar`.

Search, playback, downloads, Discover and the settings page pick it up from
`ProviderInfo`. `resolve` returns a `Locator` (a file, an address or a segmented
stream), which is all the playback engine ever sees. Put an answer recorded from
the real API in a unit test, and a live check in `tests/live_providers.rs`.
