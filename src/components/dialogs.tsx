// Everything that opens on top of the app and asks for something.

import { open } from "@tauri-apps/plugin-dialog";
import { Check, ImagePlus, LoaderCircle, Plus, Trash2, Wand2, X } from "lucide-react";
import { type FormEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { isTouch } from "@/hooks/usePhone";
import { useAsync } from "@/hooks/useAsync";
import { plural, t, useLanguage } from "@/i18n";
import { download } from "@/services/actions";
import { api, errorText } from "@/services/api";
import { bytes, duration } from "@/services/format";
import type { CoverChoice, Playlist, RuleField, RuleOp, SmartRules, TagEdit, TagMatch, Track, Tracks } from "@/services/types";
import { go } from "@/stores/nav";
import { isMobile, patchAppearance } from "@/stores/settings";
import { closeDialog, toast, useUi } from "@/stores/ui";
import { WelcomeRows } from "@/pages/settings/Welcome";
import { BackgroundPicker } from "./BackgroundPicker";
import { KeyField } from "./ToggleKey";
import { Badge, Button, Cover, cx, Empty, IconButton, Loading, Select } from "./base";


export function DialogLayer() {
  const dialog = useUi((s) => s.dialog);
  useLanguage();
  if (!dialog) return null;
  switch (dialog.type) {
    case "playlist":
      return <PlaylistDialog playlist={dialog.playlist} smart={dialog.smart} tracks={dialog.tracks} />;
    case "tags":
      return <TagsDialog tracks={dialog.tracks} />;
    case "download":
      return <DownloadDialog track={dialog.track} />;
    case "stream":
      return <StreamDialog />;
    case "duplicates":
      return <DuplicatesDialog />;
    case "shortcuts":
      return <ShortcutsDialog />;
    case "background":
      return <Modal title={t("Background")} wide><BackgroundPicker /></Modal>;
    case "welcome":
      return <Modal title={t("Your welcome")} wide><div className="-mx-5 divide-y divide-line"><WelcomeRows /></div></Modal>;
    case "toggleKey":
      return <ToggleKeyDialog />;
    case "confirm":
      return (
        <Modal title={dialog.title}>
          <p className="text-dim text-pretty">{dialog.text}</p>
          <Actions>
            <Button look="ghost" onClick={closeDialog}>{t("Cancel")}</Button>
            <Button
              autoFocus
              look={dialog.danger ? "danger" : "solid"}
              onClick={() => {
                closeDialog();
                dialog.run();
              }}
            >
              {dialog.action}
            </Button>
          </Actions>
        </Modal>
      );
  }
}

function Modal({ title, wide, children }: { title: string; wide?: boolean; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    // The native dialog keeps focus inside and hands it back afterwards.
    ref.current?.showModal();
    // On a phone that would bring up the keyboard, or draw a ring around "Close".
    if (isTouch()) ref.current?.focus();
    else ref.current?.querySelector<HTMLElement>("input:not([type=checkbox])")?.focus();
  }, []);
  return (
    <dialog
      ref={ref}
      tabIndex={-1}
      onCancel={(e) => {
        e.preventDefault();
        closeDialog();
      }}
      onPointerDown={(e) => e.target === e.currentTarget && closeDialog()}
      className={cx("popover pop-in m-auto outline-none max-h-[86vh] overflow-hidden rounded-xl! p-0 text-text backdrop:bg-black/45", wide ? "w-[min(760px,92vw)]" : "w-[min(480px,92vw)]")}
    >
      <div className="flex max-h-[86vh] flex-col">
        <header className="flex items-center justify-between pt-5 pr-4 pb-1 pl-6 max-[699px]:pl-4">
          <h2 className="text-lg font-bold text-balance">{title}</h2>
          <IconButton size={32} label={t("Close")} onClick={closeDialog}><X className="size-4.5" /></IconButton>
        </header>
        <div className="min-h-0 overflow-y-auto overscroll-contain px-6 pt-2 pb-6 max-[699px]:px-4">{children}</div>
      </div>
    </dialog>
  );
}

const Actions = ({ children }: { children: ReactNode }) => <div className="mt-6 flex flex-wrap justify-end gap-2">{children}</div>;

function Labeled({ label, children, hint }: { label: string; children: ReactNode; hint?: string }) {
  return (
    <label className="block">
      <span className="mb-1.5 block text-[13px] font-semibold text-dim">{label}</span>
      {children}
      {hint && <span className="mt-1.5 block text-[13px] text-faint">{hint}</span>}
    </label>
  );
}

// ----------------------------------------------------------------- playlists

const FIELDS: { id: RuleField; name: string; kind: "text" | "number" | "days" | "yes" }[] = [
  { id: "genre", name: "Genre", kind: "text" },
  { id: "artist", name: "Artist", kind: "text" },
  { id: "album", name: "Album", kind: "text" },
  { id: "title", name: "Title", kind: "text" },
  { id: "format", name: "Audio format", kind: "text" },
  { id: "year", name: "Year", kind: "number" },
  { id: "duration", name: "Length in minutes", kind: "number" },
  { id: "playCount", name: "Times played", kind: "number" },
  { id: "added", name: "Date added", kind: "days" },
  { id: "lastPlayed", name: "Last played", kind: "days" },
  { id: "favorite", name: "Favorite", kind: "yes" },
];
const OPS: Record<string, { id: RuleOp; name: string }[]> = {
  text: [
    { id: "contains", name: "contains" },
    { id: "is", name: "is" },
    { id: "isNot", name: "is not" },
    { id: "notContains", name: "does not contain" },
  ],
  number: [
    { id: "atLeast", name: "is at least" },
    { id: "atMost", name: "is at most" },
    { id: "is", name: "is" },
  ],
  days: [
    { id: "inLast", name: "in the last (days)" },
    { id: "notInLast", name: "not in the last (days)" },
  ],
  yes: [
    { id: "is", name: "is marked" },
    { id: "isNot", name: "is not marked" },
  ],
};
const EMPTY_RULES: SmartRules = {
  matchAll: true, rules: [{ field: "genre", op: "contains", value: "" }], sort: "artist", descending: false, limit: 0,
};
const SMART_SORTS = [
  { id: "artist", name: "Artist" }, { id: "title", name: "Title" }, { id: "album", name: "Album" },
  { id: "year", name: "Year" }, { id: "duration", name: "Length" }, { id: "added", name: "Date added" },
  { id: "plays", name: "Times played" }, { id: "lastPlayed", name: "Last played" }, { id: "random", name: "Shuffled daily" },
] as const;

function PlaylistDialog({ playlist, smart, tracks }: { playlist?: Playlist; smart?: boolean; tracks?: Tracks }) {
  const [name, setName] = useState(playlist?.name ?? "");
  const [description, setDescription] = useState(playlist?.description ?? "");
  const [rules, setRules] = useState<SmartRules | null>(playlist?.rules ?? (smart ? EMPTY_RULES : null));
  const [error, setError] = useState<string | null>(null);
  const change = (patch: Partial<SmartRules>) => setRules((r) => ({ ...r!, ...patch }));
  const changeRule = (i: number, patch: Partial<SmartRules["rules"][number]>) =>
    change({ rules: rules!.rules.map((r, j) => (i === j ? { ...r, ...patch } : r)) });

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    try {
      if (playlist) await api.updatePlaylist(playlist.id, name, description, rules);
      else {
        const id = await api.createPlaylist({ name, description, rules, tracks });
        if (!tracks) go({ page: "playlist", id });
        else toast(t("Created {name}.", { name }), "info", { label: t("Open"), run: () => go({ page: "playlist", id }) });
      }
      closeDialog();
    } catch (e) {
      setError(errorText(e));
    }
  };

  return (
    <Modal wide={!!rules} title={playlist ? t("Edit playlist") : rules ? t("New smart playlist") : t("New playlist")}>
      <form onSubmit={(e) => void submit(e)} className="space-y-4">
        <Labeled label={t("Name")}>
          <input autoFocus className="field w-full" value={name} maxLength={200} onChange={(e) => setName(e.target.value)} />
        </Labeled>
        <Labeled label={t("Description")}>
          <input className="field w-full" value={description} maxLength={500} placeholder={t("Optional")} onChange={(e) => setDescription(e.target.value)} />
        </Labeled>
        {rules && (
          <fieldset className="space-y-3 rounded-lg border border-line p-4">
            <div className="flex flex-wrap items-center gap-2">
              {t("Songs that match")}
              <Select
                label={t("How rules combine")}
                value={rules.matchAll ? "all" : "any"}
                onChange={(v) => change({ matchAll: v === "all" })}
                choices={[{ id: "all", name: t("all rules") }, { id: "any", name: t("any rule") }]}
              />
            </div>
            {rules.rules.map((rule, i) => {
              const field = FIELDS.find((f) => f.id === rule.field)!;
              return (
                <div key={i} className="flex flex-wrap items-center gap-2">
                  <Select
                    label={t("Field")}
                    value={rule.field}
                    choices={FIELDS.map((f) => ({ id: f.id, name: t(f.name) }))}
                    onChange={(id) => {
                      const kind = FIELDS.find((f) => f.id === id)!.kind;
                      changeRule(i, { field: id, op: OPS[kind]![0]!.id, value: kind === field.kind ? rule.value : kind === "days" ? "30" : "" });
                    }}
                  />
                  <Select label={t("Comparison")} value={rule.op} choices={OPS[field.kind]!.map((o) => ({ id: o.id, name: t(o.name) }))} onChange={(op) => changeRule(i, { op })} />
                  {field.kind !== "yes" && (
                    <input
                      aria-label={t("Value")}
                      className="field min-w-0 flex-1 basis-28"
                      inputMode={field.kind === "text" ? "text" : "decimal"}
                      value={rule.value}
                      onChange={(e) => changeRule(i, { value: e.target.value })}
                    />
                  )}
                  <IconButton size={32} label={t("Remove rule")} disabled={rules.rules.length === 1} onClick={() => change({ rules: rules.rules.filter((_, j) => j !== i) })}><Trash2 className="size-4" /></IconButton>
                </div>
              );
            })}
            <Button look="ghost" className="-ml-3" icon={<Plus className="size-4" />} onClick={() => change({ rules: [...rules.rules, { field: "artist", op: "contains", value: "" }] })}>{t("Add rule")}</Button>
            <div className="flex flex-wrap items-center gap-2 border-t border-line pt-3">
              {t("Sort by")}
              <Select label={t("Sort by")} value={rules.sort} choices={SMART_SORTS.map((s) => ({ id: s.id, name: t(s.name) }))} onChange={(sort) => change({ sort })} />
              {rules.sort !== "random" && (
                <Select label={t("Direction")} value={rules.descending ? "down" : "up"} choices={[{ id: "up", name: t("Ascending") }, { id: "down", name: t("Descending") }]} onChange={(v) => change({ descending: v === "down" })} />
              )}
              <span className="ml-auto flex items-center gap-2">
                {t("At most")}
                <input aria-label={t("Largest number of songs")} type="number" min={0} className="field w-24" value={rules.limit || ""} placeholder={t("All")} onChange={(e) => change({ limit: Math.max(0, Number(e.target.value) || 0) })} />
              </span>
            </div>
          </fieldset>
        )}
        {error && <p role="alert" className="text-danger">{error}</p>}
        <Actions>
          <Button look="ghost" onClick={closeDialog}>{t("Cancel")}</Button>
          <Button type="submit" look="solid" disabled={!name.trim()}>{playlist ? t("Save") : t("Create")}</Button>
        </Actions>
      </form>
    </Modal>
  );
}

// ----------------------------------------------------------------- tags

type Form = Record<"title" | "artist" | "album" | "albumArtist" | "genre" | "releaseDate" | "trackNo" | "discNo", string>;

const TAG_FIELDS: { id: keyof Form; name: string; wide?: boolean; single?: boolean }[] = [
  { id: "title", name: "Title", wide: true, single: true },
  { id: "artist", name: "Artist", wide: true },
  { id: "album", name: "Album", wide: true },
  { id: "albumArtist", name: "Album artist", wide: true },
  { id: "genre", name: "Genre" },
  { id: "releaseDate", name: "Year or date" },
  { id: "trackNo", name: "Track number", single: true },
  { id: "discNo", name: "Disc number" },
];

const formOf = (x: Track): Form => ({
  title: x.title, artist: x.artist, album: x.album, albumArtist: x.albumArtist, genre: x.genre,
  releaseDate: x.year ? String(x.year) : "", trackNo: x.trackNo ? String(x.trackNo) : "", discNo: x.discNo ? String(x.discNo) : "",
});

function TagsDialog({ tracks }: { tracks: Track[] }) {
  const many = tracks.length > 1;
  const [before] = useState<Form>(() => {
    const forms = tracks.map(formOf);
    const first = { ...forms[0]! };
    for (const key of Object.keys(first) as (keyof Form)[]) if (forms.some((f) => f[key] !== first[key])) first[key] = "";
    return first;
  });
  const mixed = (key: keyof Form) => many && tracks.some((x) => formOf(x)[key] !== formOf(tracks[0]!)[key]);
  const [form, setForm] = useState(before);
  const [touched, setTouched] = useState<ReadonlySet<keyof Form>>(new Set());
  const [cover, setCover] = useState<CoverChoice>({ type: "keep" });
  const [matches, setMatches] = useState<TagMatch[] | null>(null);
  const [busy, setBusy] = useState<"save" | "lookup" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const set = (key: keyof Form, value: string) => {
    setForm((f) => ({ ...f, [key]: value }));
    setTouched((s) => new Set(s).add(key));
  };

  const run = async (kind: "save" | "lookup", work: () => Promise<void>) => {
    setBusy(kind);
    setError(null);
    try {
      await work();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  };
  const save = () =>
    run("save", async () => {
      const edit: TagEdit = {};
      for (const key of touched) {
        const value = form[key].trim();
        if (key === "trackNo" || key === "discNo") {
          if (value && !/^\d{1,4}$/.test(value)) throw t("Track and disc numbers must be whole numbers.");
          edit[key] = Number(value || 0);
        } else edit[key] = value;
      }
      await api.editTags(tracks.map((x) => x.id!), edit, cover);
      toast(plural(tracks.length, "Saved the details of {n} song.", "Saved the details of {n} songs."));
      closeDialog();
    });
  const apply = (m: TagMatch) => {
    const values: Partial<Form> = {
      title: m.title, artist: m.artist, album: m.album, albumArtist: m.albumArtist, releaseDate: m.releaseDate,
      genre: m.genre || form.genre, trackNo: m.trackNo ? String(m.trackNo) : form.trackNo, discNo: m.discNo ? String(m.discNo) : form.discNo,
    };
    for (const [key, value] of Object.entries(values)) if (value) set(key as keyof Form, value);
    setCover({ type: "web", url: m.coverUrl });
    setMatches(null);
  };
  const pickCover = async () => {
    const path = await open({ multiple: false, filters: [{ name: t("Pictures"), extensions: ["jpg", "jpeg", "png"] }] });
    if (typeof path === "string") setCover({ type: "file", path });
  };
  const coverNote = { keep: null, remove: t("The cover will be removed."), file: cover.type === "file" ? cover.path.split(/[\\/]/).pop() : "", web: t("The cover of that album will be used.") }[cover.type];

  return (
    <Modal wide title={many ? t("Edit {n} songs", { n: tracks.length }) : t("Edit details")}>
      <div className="grid grid-cols-[132px_1fr] gap-6 max-[699px]:grid-cols-1 max-[699px]:[&>div:first-child]:mx-auto max-[699px]:[&>div:first-child]:w-33">
        <div>
          <Cover art={cover.type === "keep" ? (many && tracks.some((x) => x.art !== tracks[0]!.art) ? null : tracks[0]!.art) : null} size="m" className="aspect-square w-full rounded-md" />
          <div className="mt-2 flex justify-center gap-1">
            {!isMobile() && <IconButton size={32} label={t("Choose a cover")} onClick={() => void pickCover()}><ImagePlus className="size-4.5" /></IconButton>}
            <IconButton size={32} label={t("Remove the cover")} onClick={() => setCover({ type: "remove" })}><Trash2 className="size-4.5" /></IconButton>
          </div>
          {coverNote && <p className="mt-1 text-center text-[13px] break-words text-dim">{coverNote}</p>}
        </div>
        <div className="grid grid-cols-2 gap-3">
          {TAG_FIELDS.filter((f) => !(many && f.single)).map((f) => (
            <div key={f.id} className={cx(f.wide && "col-span-2")}>
              <Labeled label={t(f.name)}>
                <input className="field w-full" value={form[f.id]} placeholder={mixed(f.id) && !touched.has(f.id) ? t("Different values") : ""} onChange={(e) => set(f.id, e.target.value)} />
              </Labeled>
            </div>
          ))}
        </div>
      </div>
      {matches && (
        <div className="mt-5">
          <h3 className="mb-2 font-semibold">{matches.length ? t("Pick the right one") : t("MusicBrainz knows no song like this.")}</h3>
          <ul className="max-h-56 space-y-1 overflow-y-auto">
            {matches.map((m, i) => (
              <li key={i}>
                <button type="button" onClick={() => apply(m)} className="flex w-full items-center gap-3 rounded-md bg-raised px-3 py-2 text-left hover:bg-hover">
                  <span className="min-w-0 flex-1">
                    <span className="block truncate font-medium">{m.title} <span className="text-dim">· {m.artist}</span></span>
                    <span className="block truncate text-[13px] text-dim">{[m.album, m.releaseDate.slice(0, 4)].filter(Boolean).join(" · ")}</span>
                  </span>
                  <span className="text-[13px] text-dim tabular-nums">{duration(m.durationMs)}</span>
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
      {error && <p role="alert" className="mt-4 text-danger">{error}</p>}
      <Actions>
        {!many && (
          <Button
            className="mr-auto"
            disabled={busy !== null}
            icon={busy === "lookup" ? <LoaderCircle className="size-4 animate-spin" /> : <Wand2 className="size-4" />}
            onClick={() => void run("lookup", async () => setMatches(await api.lookupTags(form.title, form.artist)))}
          >
            {t("Look up in MusicBrainz")}
          </Button>
        )}
        <Button look="ghost" onClick={closeDialog}>{t("Cancel")}</Button>
        <Button look="solid" disabled={busy !== null || (!touched.size && cover.type === "keep")} onClick={() => void save()}>{busy === "save" ? t("Saving…") : t("Save")}</Button>
      </Actions>
    </Modal>
  );
}

// ------------------------------------------------------------- downloads

function DownloadDialog({ track }: { track: Track }) {
  const options = useAsync(() => api.downloadOptions(track), [track.providerRef]);
  return (
    <Modal title={t("Download")}>
      <div className="mb-4 flex items-center gap-3">
        <Cover art={track.art} size="s" className="size-12 rounded-sm" />
        <div className="min-w-0">
          <p className="truncate font-semibold">{track.title}</p>
          <p className="truncate text-dim">{[track.artist, track.license].filter(Boolean).join(" · ")}</p>
        </div>
      </div>
      {options.loading && <Loading label={t("Asking the source what it offers…")} />}
      {options.error && <p role="alert" className="text-danger">{options.error}</p>}
      <ul className="space-y-1.5">
        {options.data?.map((o) => (
          <li key={o.id}>
            <button
              type="button"
              onClick={() => {
                download([track], o.id);
                closeDialog();
              }}
              className="flex w-full items-center gap-3 rounded-md bg-raised px-4 py-3 text-left hover:bg-hover"
            >
              <span className="font-semibold">{o.format}</span>
              <Badge strong={o.lossless}>{o.lossless ? t("Lossless") : t("Lossy")}</Badge>
              {o.bitrateKbps && <span className="text-[13px] text-dim">{o.bitrateKbps} kbps</span>}
              <span className="ml-auto text-[13px] text-dim">{o.size ? bytes(o.size) : ""}</span>
            </button>
          </li>
        ))}
      </ul>
    </Modal>
  );
}

function StreamDialog() {
  const [address, setAddress] = useState("");
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const track = await api.addStream(address, name);
      toast(t("Added {title} to your library.", { title: track.title }), "info", {
        label: t("Play"),
        run: () => void api.play({ type: "list", tracks: [track] }),
      });
      closeDialog();
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  };
  return (
    <Modal title={t("Add a stream")}>
      <form onSubmit={(e) => void submit(e)} className="space-y-4">
        <Labeled label={t("Address")} hint={t("A radio stream, a podcast episode or any audio file on the web. Links to .pls and .m3u files work too.")}>
          <input autoFocus type="url" className="field w-full" value={address} placeholder="https://" onChange={(e) => setAddress(e.target.value)} />
        </Labeled>
        <Labeled label={t("Name")}>
          <input className="field w-full" value={name} placeholder={t("Taken from the stream if left empty")} onChange={(e) => setName(e.target.value)} />
        </Labeled>
        {error && <p role="alert" className="text-danger">{error}</p>}
        <Actions>
          <Button look="ghost" onClick={closeDialog}>{t("Cancel")}</Button>
          <Button type="submit" look="solid" disabled={!address.trim() || busy}>{busy ? t("Checking…") : t("Add stream")}</Button>
        </Actions>
      </form>
    </Modal>
  );
}

function DuplicatesDialog() {
  const found = useAsync(() => api.duplicates(), []);
  return (
    <Modal wide title={t("Duplicate songs")}>
      {found.loading && <Loading label={t("Comparing your songs…")} />}
      {found.error && <p role="alert" className="text-danger">{found.error}</p>}
      {found.data?.length === 0 && <Empty icon={<Check />} title={t("No duplicates")} text={t("No two songs in your library share a title, artist and length.")} />}
      {found.data && found.data.length > 0 && <p className="mb-4 text-dim">{t("These songs share a title, artist and length. Use “Show in folder” to compare or delete a file.")}</p>}
      {found.data?.slice(0, 60).map((group) => (
        <div key={group[0]!.id} className="mb-4 rounded-lg border border-line p-1">
          {group.map((x) => (
            <div key={x.id} className="flex items-center gap-3 px-3 py-2">
              <span className="min-w-0 flex-1">
                <span className="block truncate font-medium">{x.title} <span className="text-dim">· {x.artist}</span></span>
                <span className="block truncate text-[13px] text-dim">{x.providerRef}</span>
              </span>
              <Badge>{x.codec}{x.bitrateKbps ? ` ${x.bitrateKbps}` : ""}</Badge>
              {!isMobile() && <Button onClick={() => void api.reveal({ id: x.id! }).catch((e) => toast(errorText(e), "error"))}>{t("Show in folder")}</Button>}
            </div>
          ))}
        </div>
      ))}
    </Modal>
  );
}

/** Asked once, when the panels float for the first time. */
function ToggleKeyDialog() {
  const [chosen, setChosen] = useState("");
  const skip = () => {
    patchAppearance({ islands: { asked: true } });
    closeDialog();
  };
  return (
    <Modal title={t("Show and hide with one key")}>
      <p className="mb-5 text-dim text-pretty">{t("Undertone now floats on your desktop. Pick a key that hides it and brings it back, whatever program you are in. F8 or Ctrl + Alt + U work well.")}</p>
      <KeyField large onChosen={setChosen} />
      <p className="mt-4 text-[13px] text-dim">{t("Drag a panel by its top edge to move it, and by its corner to resize it.")}</p>
      <Actions>
        {!chosen && <Button look="ghost" onClick={skip}>{t("Skip for now")}</Button>}
        <Button look="solid" disabled={!chosen} onClick={closeDialog}>{t("Done")}</Button>
      </Actions>
    </Modal>
  );
}

const SHORTCUTS = [
  ["Space", "Play or pause"], ["Ctrl →", "Next song"], ["Ctrl ←", "Previous song"], ["→  ←", "Forward or back 10 seconds"],
  ["Ctrl ↑ ↓", "Volume"], ["M", "Mute"], ["S", "Shuffle"], ["R", "Repeat"], ["L", "Add to favorites"], ["Q", "Queue"], ["N", "Now playing"], ["F11", "Full screen"],
  ["Ctrl K", "Search"], ["Ctrl M", "Mini player"], ["Alt ← →", "Back and forward"], ["Ctrl ,", "Settings"], ["?", "This list"],
] as const;

function ShortcutsDialog() {
  return (
    <Modal title={t("Keyboard shortcuts")}>
      <dl className="grid grid-cols-[auto_1fr] items-center gap-x-6 gap-y-2">
        {SHORTCUTS.map(([keys, what]) => (
          <div key={keys} className="contents">
            <dt><kbd className="rounded-sm border border-line bg-raised px-2 py-0.5 font-sans text-[13px] font-semibold">{keys}</kbd></dt>
            <dd className="text-dim">{t(what)}</dd>
          </div>
        ))}
      </dl>
    </Modal>
  );
}

