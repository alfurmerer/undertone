// Albums by genre, chosen anew every day or every Monday.

import { RefreshCw, WandSparkles, WifiOff } from "lucide-react";
import { useEffect, useState } from "react";
import { AlbumCard, CollectionCard, Shelf } from "@/components/Card";
import { Badge, Button, cx, Empty, IconButton, Loading, Segmented } from "@/components/base";
import { PageTitle } from "@/components/page";
import { useAsync } from "@/hooks/useAsync";
import { t } from "@/i18n";
import { api } from "@/services/api";
import type { Row } from "@/services/types";
import { useLibrary } from "@/stores/library";
import { go } from "@/stores/nav";
import { EVERY_ROW, loadRecommended, renewRow, today, useRecommended } from "@/stores/recommended";
import { useSettings } from "@/stores/settings";

type Refresh = "all" | "daily" | "weekly";

/** One row of recommended albums, with what it needs around it. */
export function RecommendedRow({ row, full }: { row: Row; full?: boolean }) {
  const sources = useLibrary((s) => s.sources);
  const renewing = useRecommended((s) => s.renewing === row.id);
  const complete = (provider: string) => sources.find((s) => s.id === provider)?.capabilities.playback === "full";
  const albums = full ? row.collections.filter((c) => complete(c.provider)) : row.collections;
  if (!albums.length) return null;
  return (
    <div id={`row-${row.id}`} className="scroll-mt-4">
      <Shelf
        title={t(row.title)}
        action={
          <>
            <Badge strong={row.daily}>{row.daily ? t("New every day") : t("New every Monday")}</Badge>
            <IconButton size={32} label={t("Show other albums")} disabled={renewing} onClick={() => renewRow(row.id)}>
              <RefreshCw className={cx("size-4", renewing && "animate-spin")} />
            </IconButton>
          </>
        }
      >
        {albums.map((c) => <CollectionCard key={c.provider + c.providerRef} item={c} showSource />)}
      </Shelf>
    </div>
  );
}

export default function Recommended() {
  const sources = useLibrary((s) => s.sources);
  const version = useLibrary((s) => s.version);
  const localOnly = useSettings((s) => s.settings.privacy.localOnly);
  const { rows, busy, error } = useRecommended();
  const [refresh, setRefresh] = useState<Refresh>("all");
  const [full, setFull] = useState(false);
  const day = today();
  useEffect(() => loadRecommended(EVERY_ROW), [sources, localOnly, day]);
  const own = useAsync(() => api.picks(day, 24), [day, version]);

  const shown = rows.filter((r) => refresh === "all" || r.daily === (refresh === "daily"));
  const manage = <Button onClick={() => go({ page: "settings", tab: "sources" })}>{t("Manage sources")}</Button>;
  return (
    <>
      <PageTitle
        actions={
          <>
            <Button look={full ? "solid" : "soft"} aria-pressed={full} onClick={() => setFull(!full)}>{t("Full albums only")}</Button>
            <Segmented<Refresh>
              label={t("Which rows")}
              value={refresh}
              onChange={setRefresh}
              choices={[{ id: "all", name: t("All") }, { id: "daily", name: t("Daily") }, { id: "weekly", name: t("Weekly") }]}
            />
          </>
        }
      >
        {t("Recommended")}
      </PageTitle>
      {shown.length > 1 && (
        <nav aria-label={t("Genres")} className="mb-7 flex flex-wrap gap-2 max-[699px]:-mx-4 max-[699px]:flex-nowrap max-[699px]:overflow-x-auto max-[699px]:px-4 max-[699px]:[scrollbar-width:none] max-[699px]:[&>*]:shrink-0">
          {shown.map((r) => (
            <button
              key={r.id}
              type="button"
              onClick={() => document.getElementById(`row-${r.id}`)?.scrollIntoView({ block: "start", behavior: "smooth" })}
              className="h-8.5 rounded-full border border-line bg-raised px-3.5 text-[13px] font-semibold text-dim transition-colors hover:bg-hover hover:text-text"
            >
              {t(r.title)}
            </button>
          ))}
        </nav>
      )}
      {refresh !== "weekly" && !!own.data?.length && (
        <Shelf title={t("From your library today")} action={<Badge strong>{t("New every day")}</Badge>}>
          {own.data.map((a) => <AlbumCard key={a.id} album={a} />)}
        </Shelf>
      )}
      {localOnly ? (
        <Empty icon={<WifiOff strokeWidth={1.5} />} title={t("Local-only mode is on")} text={t("Undertone makes no connections while it is. You can turn it off in Settings, under Privacy.")} />
      ) : (
        <>
          {shown.map((row) => <RecommendedRow key={row.id} row={row} full={full} />)}
          {busy && <Loading label={t("Asking your sources…")} />}
          {!busy && !rows.length && (
            <Empty icon={<WandSparkles strokeWidth={1.5} />} title={t("Nothing to show")} text={error ?? t("No source answered. Check your connection, or turn on more sources.")}>
              <Button look="solid" onClick={() => loadRecommended(EVERY_ROW, true)}>{t("Try again")}</Button>
              {manage}
            </Empty>
          )}
        </>
      )}
    </>
  );
}
