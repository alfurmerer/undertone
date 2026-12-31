import { ChartNoAxesColumn, Flame } from "lucide-react";
import type { ReactNode } from "react";
import { Bars, Ranking } from "@/components/Bars";
import { Button, Cover, Empty } from "@/components/base";
import { PageTitle, Tabs } from "@/components/page";
import { StaticTrackList } from "@/components/TrackList";
import { useAsync } from "@/hooks/useAsync";
import { plural, t, useLanguage } from "@/i18n";
import { api } from "@/services/api";
import { longDuration } from "@/services/format";
import { periods, weekdays } from "@/services/listening";
import type { Stats } from "@/services/types";
import { useLibrary } from "@/stores/library";
import { go, setTab } from "@/stores/nav";
import { useSettings } from "@/stores/settings";

const SPANS = [
  { id: "7", name: "Week" },
  { id: "30", name: "Month" },
  { id: "90", name: "3 months" },
  { id: "365", name: "Year" },
  { id: "0", name: "All time" },
];

export default function Statistics({ tab }: { tab: string }) {
  const language = useLanguage();
  const version = useLibrary((s) => s.version);
  const kept = useSettings((s) => s.settings.privacy.savePlayHistory);
  const span = SPANS.some((s) => s.id === tab) ? tab : "30";
  const { data } = useAsync(async () => ({ span, stats: await api.stats(Number(span)) }), [span, version]);
  return (
    <div className="mx-auto max-w-6xl">
      <PageTitle>{t("Statistics")}</PageTitle>
      <Tabs value={span} onChange={setTab} tabs={SPANS.map((s) => ({ id: s.id, name: t(s.name) }))} />
      {!kept && (
        <p className="glass mb-5 flex flex-wrap items-center justify-between gap-3 rounded-lg! px-5 py-3">
          {t("Your listening history is turned off, so nothing new is counted.")}
          <Button onClick={() => go({ page: "settings", tab: "privacy" })}>{t("Privacy settings")}</Button>
        </p>
      )}
      {data && (data.stats.plays ? <Numbers stats={data.stats} span={data.span} language={language} /> : (
        <Empty icon={<ChartNoAxesColumn strokeWidth={1.5} />} title={t("Nothing to count yet")} text={t("Songs you listen to for a while appear here. All of it stays on this device.")} />
      ))}
    </div>
  );
}

function Numbers({ stats, span, language }: { stats: Stats; span: string; language: string }) {
  const today = new Date();
  const days = stats.daily.length;
  const change = span !== "0" && stats.msBefore > 0 ? Math.round((stats.msPlayed / stats.msBefore - 1) * 100) : null;
  const hour = (h: number) => new Date(2026, 0, 1, h).toLocaleTimeString(language, { hour: "numeric" });
  const plays = (n: number) => plural(n, "{n} play", "{n} plays");
  const favourite = stats.hours.indexOf(Math.max(...stats.hours));
  return (
    <>
      <div className="mb-6 grid grid-cols-2 gap-3 md:grid-cols-4">
        <Tile name={t("Listening time")} value={longDuration(stats.msPlayed)} note={change === null ? undefined : change === 0 ? t("The same as before") : change > 0 ? t("{n}% more than before", { n: change }) : t("{n}% less than before", { n: -change })} />
        <Tile name={t("Songs played")} value={stats.plays.toLocaleString(language)} note={plural(stats.songs, "{n} different song", "{n} different songs")} />
        <Tile name={t("Artists")} value={stats.artists.toLocaleString(language)} note={t("{time} a day", { time: longDuration(stats.msPlayed / days) })} />
        <Tile name={t("Days in a row")} value={<span className="flex items-center gap-2">{stats.streak.toLocaleString(language)}{stats.streak > 2 && <Flame className="size-5 text-accent" />}</span>} note={stats.streak ? t("Keep it going") : t("Play a song to start")} />
      </div>
      <Panel title={t("Listening time")}>
        <Bars label={t("Listening time")} bars={periods(stats.daily, today, language)} format={longDuration} height={190} />
      </Panel>
      <div className="grid gap-x-3 md:grid-cols-2">
        <Panel title={t("Time of day")} text={t("Mostly around {hour}", { hour: hour(favourite) })}>
          <Bars label={t("Time of day")} bars={stats.hours.map((value, h) => ({ value, name: hour(h), label: h % 6 === 0 ? hour(h) : undefined }))} format={longDuration} height={120} />
        </Panel>
        <Panel title={t("Day of the week")}>
          <Bars label={t("Day of the week")} bars={weekdays(stats.daily, today, language)} format={longDuration} height={120} />
        </Panel>
        {stats.topArtists.length > 0 && <Panel title={t("Top artists")}><Ranking items={stats.topArtists} format={plays} /></Panel>}
        {stats.topGenres.length > 0 && <Panel title={t("Top genres")}><Ranking items={stats.topGenres} format={plays} onOpen={(name) => go({ page: "genre", name })} /></Panel>}
      </div>
      {stats.topAlbums.length > 0 && (
        <Panel title={t("Top albums")}>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(130px,1fr))] gap-4">
            {stats.topAlbums.map((a) => (
              <button key={a.id} type="button" onClick={() => go({ page: "album", id: a.id })} className="lift min-w-0 text-left">
                <Cover art={a.art} size="m" className="mb-2 aspect-square w-full rounded-lg" />
                <span className="block truncate font-semibold">{a.title}</span>
                <span className="block truncate text-[13px] text-dim">{plays(a.plays)}</span>
              </button>
            ))}
          </div>
        </Panel>
      )}
      <section className="mb-8">
        <h2 className="mb-3 text-lg font-bold">{t("Top songs")}</h2>
        <StaticTrackList items={stats.topTracks} detail={(x) => plays(stats.topPlays[stats.topTracks.indexOf(x)] ?? 0)} />
      </section>
    </>
  );
}

function Tile({ name, value, note }: { name: string; value: ReactNode; note?: string }) {
  return (
    <div className="glass min-w-0 rounded-lg! px-5 py-4 max-[699px]:px-4">
      <p className="truncate text-[13px] text-dim">{name}</p>
      <div className="mt-1 text-[clamp(1.25rem,2.4vw,1.75rem)] leading-tight font-bold tracking-tight">{value}</div>
      {note && <p className="mt-1 truncate text-[13px] text-faint">{note}</p>}
    </div>
  );
}

function Panel({ title, text, children }: { title: string; text?: string; children: ReactNode }) {
  return (
    <section className="glass mb-3 min-w-0 rounded-lg! p-5">
      <header className="mb-4 flex items-baseline justify-between gap-4">
        <h2 className="text-lg font-bold">{title}</h2>
        {text && <p className="truncate text-[13px] text-dim">{text}</p>}
      </header>
      {children}
    </section>
  );
}
