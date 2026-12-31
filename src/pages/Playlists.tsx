import { CalendarPlus, FileInput, Flame, Gem, History, ListMusic, Plus, Sparkles, Timer } from "lucide-react";
import { CardGrid, PlaylistCard } from "@/components/Card";
import { Button, Empty } from "@/components/base";
import { PageTitle } from "@/components/page";
import { t } from "@/i18n";
import { importPlaylist } from "@/services/actions";
import { api } from "@/services/api";
import type { SmartRules } from "@/services/types";
import { useLibrary } from "@/stores/library";
import { act } from "@/stores/player";
import { isMobile } from "@/stores/settings";
import { openDialog } from "@/stores/ui";

const smart = (field: SmartRules["rules"][0]["field"], op: SmartRules["rules"][0]["op"], value: string, sort: SmartRules["sort"], descending = true): SmartRules => ({
  matchAll: true, rules: [{ field, op, value }], sort, descending, limit: 100,
});

/** Smart playlists worth having, made with one press. */
const READY = [
  { name: "Added this month", text: "What joined your library in the last 30 days", icon: CalendarPlus, rules: smart("added", "inLast", "30", "added") },
  { name: "On repeat", text: "Songs you played five times or more", icon: Flame, rules: smart("playCount", "atLeast", "5", "plays") },
  { name: "Long time no hear", text: "Nothing you played in the last 90 days", icon: History, rules: smart("lastPlayed", "notInLast", "90", "random") },
  { name: "Lossless gems", text: "Your FLAC files, mixed", icon: Gem, rules: smart("format", "contains", "FLAC", "random") },
  { name: "Short and sweet", text: "Songs of three minutes at most", icon: Timer, rules: smart("duration", "atMost", "3", "random") },
];

export default function Playlists() {
  const playlists = useLibrary((s) => s.playlists);
  const ready = READY.filter((r) => !playlists.some((p) => p.name === t(r.name)));
  return (
    <>
      <PageTitle
        actions={
          <>
            {!isMobile() && <Button look="ghost" icon={<FileInput className="size-4" />} onClick={() => void importPlaylist()}>{t("Import")}</Button>}
            <Button icon={<Sparkles className="size-4" />} onClick={() => openDialog({ type: "playlist", smart: true })}>{t("New smart playlist")}</Button>
            <Button look="solid" icon={<Plus className="size-4" />} onClick={() => openDialog({ type: "playlist" })}>{t("New playlist")}</Button>
          </>
        }
      >
        {t("Playlists")}
      </PageTitle>
      {playlists.length === 0 ? (
        <Empty icon={<ListMusic strokeWidth={1.5} />} title={t("No playlists yet")} text={t("Make one by hand, or a smart playlist that fills itself from rules such as “added in the last 30 days”.")} />
      ) : (
        <CardGrid total={playlists.length} item={(i) => playlists[i]} render={(p) => <PlaylistCard playlist={p} />} />
      )}
      {ready.length > 0 && (
        <section className="mt-9">
          <h2 className="mb-3 text-xl font-bold">{t("Ready-made")}</h2>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-2.5">
            {ready.map(({ name, text, icon: Icon, rules }) => (
              <button key={name} type="button" onClick={() => act(api.createPlaylist({ name: t(name), rules }))} className="glass flex items-center gap-3.5 rounded-lg! p-3.5 text-left transition-colors hover:bg-hover!">
                <Icon className="size-5 shrink-0 text-accent" />
                <span className="min-w-0 flex-1">
                  <span className="block font-semibold">{t(name)}</span>
                  <span className="block text-[13px] text-dim">{t(text)}</span>
                </span>
                <Plus className="size-4 shrink-0 text-faint" />
              </button>
            ))}
          </div>
        </section>
      )}
    </>
  );
}
