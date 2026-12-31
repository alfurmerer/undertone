# Undertone

A small, fast music player for **Windows, Android and iPhone**. It plays your own
files first, finds more online and recommends albums. It is made of liquid glass,
or plain panels if you prefer, or no window at all: just islands on your desktop.

**[Website](https://alfurmerer.github.io/undertone)** ·
**[Download](https://github.com/alfurmerer/undertone/releases/latest)**

![The Home page in the Liquid Glass interface](site/img/glass.jpg)

| | |
| --- | --- |
| ![Now Playing in front of a black hole](site/img/blackhole.jpg) | ![The library on pure black with rainbow accents](site/img/black.jpg) |

## Install it

| For | File in the [latest release](https://github.com/alfurmerer/undertone/releases/latest) | Then |
| --- | --- | --- |
| Windows 10, 11 | `Undertone-Windows.exe` | Run it. It is not signed, so Windows warns once: choose **More info › Run anyway** |
| Android 8+ | `Undertone-Android.apk` | Open it on the phone and allow the installation |
| iPhone, iOS 16.4+ | `Undertone-iPhone.ipa` | Sign it with your own Apple ID, for example with AltStore: [how](docs/phones.md#install-it-on-an-iphone) |

Choose your music folder and press play. In the Windows app, <kbd>?</kbd> shows the
keyboard shortcuts.

Most sources work straight away. Turn on **YouTube** in Settings › Sources, then
paste a YouTube or YouTube Music link into the search. Jamendo, SoundCloud and
searching YouTube by name need a key of your own:
[docs/providers.md](docs/providers.md) explains how to get one.

## What it does

- **Plays** FLAC, WAV, MP3, AAC, ALAC, OGG Vorbis, Opus and AIFF, without gaps,
  with crossfade, speed control, ReplayGain, device selection and a 10-band
  equalizer whose frequencies you can move. The real format, bitrate, sample
  rate and bit depth are always shown.
- **Recommended** albums for nineteen genres, from album charts, open archives and
  your own library. Some rows change every day, the others every week.
- **Library** with folder watching, tag and cover editing, MusicBrainz lookup,
  duplicate finder, favorites, history and statistics.
- **Playlists** you order by dragging, smart playlists that fill themselves, and
  import and export as M3U8 and XSPF.
- **One search** across your files and every source you leave on. A song you play
  from it is followed by similar songs, not by the next result.
- **YouTube and YouTube Music** in the same queue as everything else, shown in
  YouTube's own player.
- **Downloads** only where the source allows them, with pause, resume, retry and
  file name templates. Files are saved as offered and never converted.
- **Three interfaces**: Liquid Glass, frosted panes over a slow silver fluid;
  Classic, the calm original; and on Windows Floating Islands, where every panel
  lies on the desktop by itself and one key shows or hides them all.
- **A Home page that knows you**: it greets you by name, differently each time, in
  a font you pick, with greetings of your own and a surprise now and then.
- **Statistics**: listening time by day, hour and weekday, and your most played
  artists, albums, songs and genres.
- **Backgrounds**: liquid chrome, black silk, mercury, cosmos, stars, snow, black hole, rainbow, rain, sunset, ocean,
  fireflies, synthwave, city lights, all black, the cover of the song, gradients,
  and visualizers. Accents in any color, from the cover, or in all of them.
- **Now Playing** with eight visualizers, timed lyrics and full screen, and a
  page of its own for the visualizers.
- **Mini player** made of glass, in four shapes (Windows).
- **Private**: no account, no ads of its own and no tracking. Pages, scripts and
  pictures from anywhere else are blocked; YouTube's player is the one exception,
  and only once you turn YouTube on. Local-only mode stops every connection.
  English and Italian.

## Build it

You need [Rust](https://rustup.rs) 1.91 or newer with the MSVC build tools,
[Node.js](https://nodejs.org) 22 or newer, and CMake for the Opus decoder.

```
npm install
npm run tauri dev       run while developing
npm run tauri build     make the Windows installer
npm test                interface tests
```

Rust tests run with `cargo test` inside `src-tauri`. The installer ends up in
`src-tauri/target/release/bundle/nsis`. [docs/phones.md](docs/phones.md) covers
the phone apps, and [docs/architecture.md](docs/architecture.md) explains how the
code fits together and how to add a source.

## How light it is

Measured on the release build, on one Windows 11 PC with a 240 Hz screen. Memory
is private working set. The web view is part of Windows and makes up most of the
total while a window is open.

| Situation | Undertone | With web view | Processor, of one core |
| --- | --- | --- | --- |
| Liquid Glass, paused | 15 MB | 165 MB | 4% |
| Liquid Glass, playing | 16 MB | 196 MB | 17% |
| Liquid Glass, visualizer page | 15 MB | 189 MB | 46% |
| Classic, playing | 16 MB | 201 MB | 2% |
| Floating Islands, playing | 14 MB | 176 MB | 2% |
| Floating Islands, hidden with the key | 14 MB | 176 MB | under 1% |
| Playing in the notification area | 15 MB | 15 MB | under 1% |

Moving backgrounds also use the graphics chip. They pause when the window is out
of sight. The Windows installer is 8 MB, the Android package 39 MB.

The first picture appears about 0.6 seconds after starting. With 100,000 songs,
searching or opening a sorted list takes 3 to 25 milliseconds. Far down a list
sorted by genre, year or length it can take 145. Scrolling stays above 200 frames
a second.

## Known limits

- Playback goes through the shared Windows mixer, so Windows may convert the
  sample rate. Exclusive mode is not there yet.
- SoundCloud, Jamendo and searching YouTube by name are written from their
  official documentation but have not been tried with real keys.
- YouTube shows its own ads in its player, pauses while the player is hidden or
  covered, and has no equalizer, visualizer or gapless playback. Its rules for apps
  ask for the first two. On an iPhone its songs open in the browser.
- Radio stations that only offer segmented HLS streams do not play.
- The app does not update itself. The link at the bottom of the sidebar leads to
  new versions.
- The iPhone app is built and packed by GitHub but has not been tried on a real
  iPhone yet.

## Security

Found a hole? Please open an issue that only says so, without details, and they
can be shared in private from there.

## License

[MIT](LICENSE). The typeface is Hanken Grotesk. The welcome can also use Fraunces,
Instrument Serif, Space Grotesk, Unbounded, Caveat and JetBrains Mono. All are
under the SIL Open Font License.
