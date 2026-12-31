import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen, FolderPlus, Keyboard, X } from "lucide-react";
import { useState } from "react";
import { Button, IconButton, Range, Select } from "@/components/base";
import { GitHubMark } from "@/components/GitHubMark";
import { useAsync } from "@/hooks/useAsync";
import { LANGUAGES, plural, t } from "@/i18n";
import { addMusicFolder } from "@/services/actions";
import { api, errorText } from "@/services/api";
import { bytes } from "@/services/format";
import { RELEASES } from "@/services/links";
import { useLibrary } from "@/stores/library";
import { act } from "@/stores/player";
import { isMobile, patchSettings, useSettings } from "@/stores/settings";
import { openDialog, toast } from "@/stores/ui";
import { Group, Row, Toggle } from "./parts";

/** What the button for a phone's own music does there. */
export const PHONE_MUSIC = () =>
  useSettings.getState().platform === "ios"
    ? t("Copy songs into the Undertone folder in the Files app, or from a computer. Then look for them here.")
    : t("Plays what is in the Music and Download folders. Android asks for your permission first.");

export function GeneralSettings() {
  const g = useSettings((s) => s.settings.general);
  const patch = (general: Partial<typeof g>) => patchSettings({ general }, 0);
  const removeFolder = (folder: string) =>
    openDialog({
      type: "confirm",
      title: t("Stop using this folder?"),
      text: t("Its songs leave your library. The files in {folder} are not touched.", { folder }),
      action: t("Remove folder"),
      run: () => patch({ libraryDirs: g.libraryDirs.filter((d) => d !== folder) }),
    });
  return (
    <>
      <Group title={t("Music folders")}>
        {g.libraryDirs.map((folder) => (
          <Row key={folder} name={folder}>
            <IconButton label={t("Remove folder")} onClick={() => removeFolder(folder)}><X className="size-4.5" /></IconButton>
          </Row>
        ))}
        {isMobile() ? (
          <Row name={t("Music on this phone")} text={PHONE_MUSIC()}>
            <Button icon={<FolderPlus className="size-4" />} onClick={() => void addMusicFolder()}>{t("Look for music")}</Button>
          </Row>
        ) : (
          <Row name={g.libraryDirs.length ? t("Add another folder") : t("No folder yet")}>
            <Button icon={<FolderPlus className="size-4" />} onClick={() => void addMusicFolder()}>{t("Choose a folder")}</Button>
          </Row>
        )}
        <Toggle name={t("Notice new files by itself")} text={isMobile() ? t("Looks for them whenever Undertone starts.") : t("Windows reports changes in these folders, so nothing runs in between.")} on={g.watchLibrary} onChange={(watchLibrary) => patch({ watchLibrary })} />
      </Group>
      <Group title={t("Start and close")}>
        {!isMobile() && <>
        <Toggle name={t("Start with Windows")} on={g.startWithWindows} onChange={(startWithWindows) => patch({ startWithWindows })} />
        <Toggle name={t("Start in the notification area")} text={t("Applies when Undertone starts with Windows.")} on={g.startInTray} disabled={!g.startWithWindows} onChange={(startInTray) => patch({ startInTray })} />
        <Toggle name={t("Keep playing when the window closes")} text={t("Undertone stays in the notification area and frees most of its memory.")} on={g.closeToTray} onChange={(closeToTray) => patch({ closeToTray })} />
        <Toggle name={t("Minimize to the notification area")} on={g.minimizeToTray} onChange={(minimizeToTray) => patch({ minimizeToTray })} />
        </>}
        <Toggle name={t("Continue where I left off")} text={t("Remembers the queue and the position.")} on={g.restoreSession} onChange={(restoreSession) => patch({ restoreSession })} />
      </Group>
      <Group title={isMobile() ? t("Language") : t("Language and keys")}>
        <Row name={t("Language")}>
          <Select label={t("Language")} value={g.language} onChange={(language) => patch({ language })} choices={LANGUAGES} />
        </Row>
        {!isMobile() && <Row name={t("Keyboard shortcuts")}>
          <Button icon={<Keyboard className="size-4" />} onClick={() => openDialog({ type: "shortcuts" })}>{t("Show the list")}</Button>
        </Row>}
      </Group>
    </>
  );
}

const PLACEHOLDERS = ["{artist}", "{albumartist}", "{album}", "{title}", "{track}", "{disc}", "{year}", "{genre}"];

export function DownloadSettings() {
  const d = useSettings((s) => s.settings.downloads);
  const folder = useAsync(() => api.downloadDirectory(), [d.directory]);
  const [template, setTemplate] = useState<string | null>(null);
  const patch = (downloads: Partial<typeof d>) => patchSettings({ downloads }, 0);
  const shown = template ?? d.template;
  const sample = { artist: "Nora Vale", albumartist: "Nora Vale", album: "Low Tide", title: "Harbour Lights", track: "03", disc: "1", year: "2024", genre: "Ambient" };
  const example = shown.replace(/\{(\w+)\}/g, (all, key: string) => sample[key as keyof typeof sample] ?? all);
  const choose = async () => {
    const chosen = await open({ directory: true, defaultPath: folder.data ?? undefined });
    if (typeof chosen === "string") patch({ directory: chosen });
  };
  return (
    <>
      <p className="mb-5 max-w-prose text-dim text-pretty">{t("Undertone downloads only what a source openly offers. Everything else can be played, but not saved.")}</p>
      <Group title={t("Files")}>
        <Row name={t("Folder")} text={folder.data}>
          {!isMobile() && folder.data && <IconButton label={t("Open folder")} onClick={() => act(api.reveal({ path: folder.data! }))}><FolderOpen className="size-4.5" /></IconButton>}
          {!isMobile() && <Button onClick={() => void choose()}>{t("Change")}</Button>}
        </Row>
        <Row stacked name={t("File names")} text={t("A slash starts a new folder.")}>
          <input
            aria-label={t("File names")}
            className="field w-full"
            spellCheck={false}
            value={shown}
            onChange={(e) => setTemplate(e.target.value)}
            onBlur={() => {
              if (template !== null) patch({ template: template.trim() });
              setTemplate(null);
            }}
          />
          <div className="mt-2 flex flex-wrap gap-1">
            {PLACEHOLDERS.map((p) => (
              <button key={p} type="button" className="rounded-sm bg-raised px-2 py-1 text-[13px] text-dim hover:bg-hover hover:text-text" onClick={() => patch({ template: `${shown}${p}` })}>{p}</button>
            ))}
          </div>
          <p className="mt-2 text-[13px] break-all text-dim">{t("Example:")} {example}.flac</p>
        </Row>
      </Group>
      <Group title={t("Quality")}>
        <Row name={t("Prefer")} text={t("Used when you download several songs at once. For one song you choose from what the source offers. Files are saved as offered, never converted.")}>
          <Select
            label={t("Prefer")}
            value={d.preferredFormat}
            onChange={(preferredFormat) => patch({ preferredFormat })}
            choices={[{ id: "lossless", name: t("Lossless first") }, { id: "mp3", name: "MP3" }, { id: "ogg", name: "Ogg Vorbis" }, { id: "smallest", name: t("Smallest file") }]}
          />
        </Row>
        <Row name={t("Downloads at the same time")}>
          <Range label={t("Downloads at the same time")} min={1} max={8} value={d.maxConcurrent} className="w-36!" onChange={(maxConcurrent) => patchSettings({ downloads: { maxConcurrent } })} />
          <span className="w-5 text-right tabular-nums">{d.maxConcurrent}</span>
        </Row>
      </Group>
      <Group title={t("Details")}>
        <Toggle name={t("Fill in missing details")} text={t("Asks MusicBrainz for the album, year and track number of a download when they are missing.")} on={d.fetchMetadata} onChange={(fetchMetadata) => patch({ fetchMetadata })} />
        <Toggle name={t("Put the cover in the file")} on={d.embedArtwork} onChange={(embedArtwork) => patch({ embedArtwork })} />
      </Group>
    </>
  );
}

export function PrivacySettings() {
  const p = useSettings((s) => s.settings.privacy);
  const version = useLibrary((s) => s.version);
  const [round, setRound] = useState(0);
  const storage = useAsync(() => api.storage(), [version, round]);
  const patch = (privacy: Partial<typeof p>) => patchSettings({ privacy }, 0);
  const run = (call: Promise<void>, done: string) =>
    call.then(() => { toast(done); setRound((n) => n + 1); }, (e) => toast(errorText(e), "error"));
  return (
    <>
      <p className="mb-5 max-w-prose text-dim text-pretty">{t("Undertone has no account, no ads of its own and no usage tracking. It only contacts what you leave on: when you search, play or download, and for the albums on Home, Recommended and Discover.")}</p>
      <Group title={t("Connections")}>
        <Toggle name={t("Local-only mode")} text={t("Makes no internet connections at all. Your files, playlists and history keep working.")} on={p.localOnly} onChange={(localOnly) => patch({ localOnly })} />
        <Toggle name={t("Ask ListenBrainz for similar songs")} text={t("Sends the title and artist of a song you play from search, nothing about you. When off, similar songs come from your library and sources only.")} on={p.askListeners} onChange={(askListeners) => patch({ askListeners })} />
      </Group>
      <Group title={t("What is remembered")} text={t("All of it stays on this device.")}>
        <Toggle name={t("Remember what I play")} text={t("Feeds Recently Played, play counts and statistics.")} on={p.savePlayHistory} onChange={(savePlayHistory) => patch({ savePlayHistory })} />
        <Toggle name={t("Remember my searches")} on={p.saveSearchHistory} onChange={(saveSearchHistory) => patch({ saveSearchHistory })} />
        <Row name={t("Search history")}>
          <Button onClick={() => void run(api.clearSearchHistory(), t("Search history cleared."))}>{t("Clear")}</Button>
        </Row>
        <Row name={t("Listening history")}>
          <Button
            look="danger"
            onClick={() =>
              openDialog({
                type: "confirm", title: t("Clear your listening history?"), text: t("This also resets play counts and statistics. It cannot be undone."),
                action: t("Clear history"), danger: true, run: () => void run(api.clearPlayHistory(), t("Listening history cleared.")),
              })
            }
          >
            {t("Clear")}
          </Button>
        </Row>
      </Group>
      <Group title={t("Storage")}>
        <Row name={t("Covers and online results")} text={storage.data ? t("{size} of covers.", { size: bytes(storage.data.artwork) }) : undefined}>
          <Button onClick={() => void run(api.clearCache(), t("Cache cleared."))}>{t("Clear")}</Button>
        </Row>
        <Row name={t("Library database")} text={storage.data ? t("{size} for {songs}.", { size: bytes(storage.data.database), songs: plural(storage.data.songs, "{n} song", "{n} songs") }) : undefined}>
          <Button onClick={() => void run(api.tidyDatabase(), t("Database tidied."))}>{t("Tidy up")}</Button>
        </Row>
        <Row name={t("Data folder")} text={storage.data?.folder}>
          {!isMobile() && storage.data && <Button onClick={() => act(api.reveal({ path: storage.data!.folder }))}>{t("Open")}</Button>}
        </Row>
      </Group>
    </>
  );
}

export function AboutSettings() {
  const version = useSettings((s) => s.version);
  return (
    <Group title="Undertone">
      <Row name={t("Version")}><span className="selectable text-dim">{version}</span></Row>
      <Row name={t("Plays")} text="FLAC, ALAC, WAV, AIFF, MP3, AAC, Ogg Vorbis, Opus" />
      <Row name={t("Song details and covers")} text={t("From MusicBrainz and the Cover Art Archive, when you ask for them.")}>
        <Button onClick={() => act(api.openPage("https://musicbrainz.org/"))}>MusicBrainz</Button>
      </Row>
      <Row name={t("Similar songs")} text={t("From ListenBrainz, an open record of what people listen to, and from the sources themselves.")}>
        <Button onClick={() => act(api.openPage("https://listenbrainz.org/"))}>ListenBrainz</Button>
      </Row>
      <Row name={t("Recommended albums")} text={t("From Apple's album charts, the Internet Archive and Audius, chosen on this device.")} />
      <Row name={t("Updates")} text={t("This version does not look for updates by itself. New ones appear on GitHub.")}>
        <Button icon={<GitHubMark className="size-4" />} onClick={() => act(api.openPage(RELEASES))}>GitHub</Button>
      </Row>
    </Group>
  );
}
