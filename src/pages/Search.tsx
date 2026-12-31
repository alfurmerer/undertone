import { CircleAlert, Clock3, SearchX, SlidersHorizontal, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { CollectionCard } from "@/components/Card";
import { Button, cx, Empty, Loading, Select } from "@/components/base";
import { GenreGrid, GenreTile } from "@/components/GenreTile";
import { Tabs } from "@/components/page";
import { StaticTrackList } from "@/components/TrackList";
import { useAsync, useDebounced } from "@/hooks/useAsync";
import { t } from "@/i18n";
import { api, errorText } from "@/services/api";
import { isLossless } from "@/services/format";
import type { SearchKind, Source, SourceAnswer, Track } from "@/services/types";
import { sourceName, useLibrary } from "@/stores/library";
import { currentVisit, go, useNav } from "@/stores/nav";
import { useSettings } from "@/stores/settings";
import { toast } from "@/stores/ui";

const KINDS: { id: SearchKind; name: string }[] = [
  { id: "tracks", name: "Songs" }, { id: "albums", name: "Albums" }, { id: "artists", name: "Artists" },
  { id: "playlists", name: "Playlists" }, { id: "genres", name: "Genres" }, { id: "podcasts", name: "Podcasts" },
  { id: "stations", name: "Radio" },
];

type Access = "any" | "full" | "downloadable" | "lossless";

const matchesAccess: Record<Access, (x: Track) => boolean> = {
  any: () => true,
  full: (x) => x.availability === "full" || x.availability === "live" || x.availability === "embedded",
  downloadable: (x) => x.downloadable,
  lossless: (x) => isLossless(x.codec),
};

/** Genres to start from when there is nothing to search for yet. */
const BROWSE = [
  "Pop", "Hip-hop", "Electronic", "Rock", "Indie", "House", "Jazz", "Classical", "Ambient", "Lo-fi", "Metal", "Folk",
  "Soul", "Techno", "Latin", "Reggae", "Blues", "Soundtrack",
];

const change = (patch: { query?: string; kind?: SearchKind }) => {
  const { key } = currentVisit(useNav.getState());
  useNav.setState((s) => ({
    visits: s.visits.map((v) => (v.key === key && v.view.page === "search" ? { ...v, scroll: 0, view: { ...v.view, ...patch } } : v)),
  }));
};

export default function Search({ text, kind }: { text: string; kind: SearchKind }) {
  const query = useDebounced(text.trim(), 260);
  const sources = useLibrary((s) => s.sources);
  const localOnly = useSettings((s) => s.settings.privacy.localOnly);
  const [chosen, setChosen] = useState<string>("");
  const [access, setAccess] = useState<Access>("any");
  const [artist, setArtist] = useState("");
  const [album, setAlbum] = useState("");
  const [genre, setGenre] = useState("");
  const [showFilters, setShowFilters] = useState(false);
  const [answers, setAnswers] = useState<SourceAnswer[]>([]);
  const [busy, setBusy] = useState(false);
  const run = useRef(0);

  const usable = sources.filter((s) => s.enabled && s.configured && s.capabilities.search.includes(kind) && (!localOnly || s.offline));
  const only = usable.some((s) => s.id === chosen) ? chosen : "";
  // An empty station search lists what is popular; every other needs a word.
  const asks = query !== "" || kind === "stations";

  useEffect(() => {
    const ticket = ++run.current;
    if (!asks) {
      setAnswers([]);
      setBusy(false);
      return;
    }
    setBusy(true);
    let first = true;
    api
      .search({ text: query, kind, providers: only ? [only] : [], limit: only ? 50 : 25 }, (answer) => {
        if (run.current !== ticket) return;
        // Old results stay until something new can take their place.
        const replace = first;
        first = false;
        setAnswers((old) => (replace ? [answer] : [...old, answer]));
      })
      .catch((e) => run.current === ticket && toast(errorText(e), "error"))
      .finally(() => {
        if (run.current !== ticket) return;
        if (first) setAnswers([]);
        setBusy(false);
      });
  }, [query, kind, only, asks]);

  // Half-typed words are not worth remembering; a query left alone is.
  useEffect(() => {
    if (query.length < 2) return;
    const timer = setTimeout(() => void api.rememberSearch(query), 2500);
    return () => clearTimeout(timer);
  }, [query]);

  const { tracks, collections, genres, failed } = useMemo(() => {
    const has = (value: string, part: string) => !part || value.toLowerCase().includes(part.toLowerCase());
    const order = (id: string) => usable.findIndex((s) => s.id === id);
    const sorted = [...answers].sort((a, b) => order(a.provider) - order(b.provider));
    const all = interleave(sorted.map((a) => a.results.tracks));
    const list = all.filter((x) => matchesAccess[access](x) && has(x.artist, artist) && has(x.album, album) && has(x.genre, genre));
    const groups = interleave(sorted.map((a) => a.results.collections)).filter((c) => has(c.subtitle || c.title, artist) && has(c.genre, genre));
    return {
      tracks: list,
      collections: groups,
      genres: [...new Set(all.map((x) => x.genre).filter(Boolean))].sort().slice(0, 40),
      failed: sorted.filter((a) => a.error),
    };
  }, [answers, access, artist, album, genre, sources]);

  const filtering = access !== "any" || !!artist || !!album || !!genre;
  const clear = () => {
    setAccess("any");
    setArtist("");
    setAlbum("");
    setGenre("");
  };

  return (
    <>
      <Tabs<SearchKind> tabs={KINDS.map((k) => ({ id: k.id, name: t(k.name) }))} value={kind} onChange={(kind) => change({ kind })}>
        <Select label={t("Source")} value={only} onChange={setChosen} className="h-8.5!" choices={[{ id: "", name: t("Every source") }, ...usable.map((s) => ({ id: s.id, name: s.name }))]} />
        <Button look={showFilters || filtering ? "soft" : "ghost"} className="h-8.5! px-3!" aria-expanded={showFilters} icon={<SlidersHorizontal className="size-4" />} onClick={() => setShowFilters(!showFilters)}>{t("Filters")}</Button>
      </Tabs>
      {showFilters && (
        <div className="glass mb-5 flex flex-wrap items-center gap-2 rounded-lg! p-3">
          <Select<Access> label={t("Availability")} value={access} onChange={setAccess} choices={[{ id: "any", name: t("Any availability") }, { id: "full", name: t("Plays in full") }, { id: "downloadable", name: t("Can be downloaded") }, { id: "lossless", name: t("Lossless") }]} />
          <input className="field w-40" placeholder={t("Artist")} aria-label={t("Artist")} value={artist} onChange={(e) => setArtist(e.target.value)} />
          <input className="field w-40" placeholder={t("Album")} aria-label={t("Album")} value={album} onChange={(e) => setAlbum(e.target.value)} />
          <input className="field w-40" placeholder={t("Genre")} aria-label={t("Genre")} list="genres" value={genre} onChange={(e) => setGenre(e.target.value)} />
          <datalist id="genres">{genres.map((g) => <option key={g} value={g} />)}</datalist>
          {filtering && <Button look="ghost" icon={<X className="size-4" />} onClick={clear}>{t("Clear filters")}</Button>}
        </div>
      )}
      {!asks ? (
        <History sources={usable} />
      ) : (
        <div aria-busy={busy} className={cx("transition-opacity", busy && answers.length > 0 && query !== text.trim() && "opacity-60")}>
          {collections.length > 0 && (
            <div className="mb-8 grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-5">
              {collections.map((c) => <CollectionCard key={`${c.provider}${c.providerRef}`} item={c} showSource />)}
            </div>
          )}
          {tracks.length > 0 && <StaticTrackList items={tracks} showSource similar={kind === "tracks"} />}
          {busy && !tracks.length && !collections.length && <Loading label={t("Searching…")} />}
          {!busy && !tracks.length && !collections.length && (
            <Empty icon={<SearchX strokeWidth={1.5} />} title={query ? t("Nothing found for “{text}”", { text: query }) : t("Nothing found")} text={filtering ? t("Your filters may hide some results.") : t("Check the spelling, or try fewer words.")}>
              {filtering && <Button onClick={clear}>{t("Clear filters")}</Button>}
            </Empty>
          )}
          {!busy && failed.length > 0 && <Failures failed={failed} />}
        </div>
      )}
    </>
  );
}

/** Takes one result from each source in turn, so no source buries the rest. */
function interleave<T>(lists: T[][]): T[] {
  const out: T[] = [];
  for (let i = 0; lists.some((l) => i < l.length); i++) for (const list of lists) if (i < list.length) out.push(list[i]!);
  return out;
}

function Failures({ failed }: { failed: SourceAnswer[] }) {
  return (
    <ul className="mt-6 space-y-1.5">
      {failed.map((a) => (
        <li key={a.provider} className="flex items-center gap-2 text-[13px] text-dim">
          <CircleAlert className="size-4 shrink-0" />
          {a.provider && `${sourceName(a.provider)}: `}{a.error!.message}
        </li>
      ))}
    </ul>
  );
}

function History({ sources }: { sources: Source[] }) {
  const [round, setRound] = useState(0);
  const history = useAsync(() => api.searchHistory(), [round]);
  const isEmpty = !history.data?.length;
  return (
    <div className="py-2">
      {!isEmpty && (
        <div className="mb-9">
          <div className="mb-2 flex items-center justify-between">
            <h2 className="font-semibold">{t("Recent searches")}</h2>
            <Button look="ghost" className="h-8!" onClick={() => void api.clearSearchHistory().then(() => setRound((n) => n + 1))}>{t("Clear")}</Button>
          </div>
          <ul className="grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-x-3">
            {history.data!.slice(0, 12).map((text) => (
              <li key={text}>
                <button type="button" onClick={() => change({ query: text })} className="flex h-10 w-full items-center gap-3 rounded-md px-3 text-left hover:bg-raised">
                  <Clock3 className="size-4 shrink-0 text-faint" />
                  <span className="truncate">{text}</span>
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
      {sources.length > 0 ? (
        <>
          <h2 className="mb-3 text-xl font-bold">{t("Browse by genre")}</h2>
          <GenreGrid>
            {BROWSE.map((name) => <GenreTile key={name} name={name} onClick={() => change({ query: name, kind: "genres" })} />)}
          </GenreGrid>
          <p className="mt-5 text-[13px] text-dim">{t("Looks through {sources}.", { sources: sources.map((s) => s.name).join(", ") })}</p>
        </>
      ) : (
        <Empty title={t("Search everything at once")} text={t("No source can search for this. Turn one on in Settings.")}>
          <Button onClick={() => go({ page: "settings", tab: "sources" })}>{t("Manage sources")}</Button>
        </Empty>
      )}
    </div>
  );
}
