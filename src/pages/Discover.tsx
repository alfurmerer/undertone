import { Compass, WifiOff } from "lucide-react";
import { useEffect, useState } from "react";
import { CollectionCard, Shelf } from "@/components/Card";
import { Badge, Button, Empty, Loading } from "@/components/base";
import { PageTitle } from "@/components/page";
import { StaticTrackList } from "@/components/TrackList";
import { t } from "@/i18n";
import { api, errorText } from "@/services/api";
import type { Shelf as ShelfData } from "@/services/types";
import { sourceName, useLibrary } from "@/stores/library";
import { go } from "@/stores/nav";
import { useSettings } from "@/stores/settings";
import { toast } from "@/stores/ui";

export default function Discover() {
  const sources = useLibrary((s) => s.sources);
  const localOnly = useSettings((s) => s.settings.privacy.localOnly);
  const [shelves, setShelves] = useState<ShelfData[]>([]);
  const [busy, setBusy] = useState(true);
  const active = sources.filter((s) => s.enabled && s.configured).map((s) => s.id).join();
  useEffect(() => {
    let current = true;
    setShelves([]);
    setBusy(true);
    api
      .discover((more) => current && setShelves((old) => [...old, ...more]))
      .catch((e) => current && toast(errorText(e), "error"))
      .finally(() => current && setBusy(false));
    return () => {
      current = false;
    };
  }, [active, localOnly]);

  const full = shelves.filter((s) => s.tracks.length + s.collections.length > 0);
  const manage = <Button onClick={() => go({ page: "settings", tab: "sources" })}>{t("Manage sources")}</Button>;
  return (
    <>
      <PageTitle actions={manage}>{t("Discover")}</PageTitle>
      {localOnly ? (
        <Empty icon={<WifiOff strokeWidth={1.5} />} title={t("Local-only mode is on")} text={t("Undertone makes no connections while it is. You can turn it off in Settings, under Privacy.")} />
      ) : (
        <>
          {full.map((shelf) =>
            shelf.tracks.length ? (
              <section key={shelf.provider + shelf.title} className="mb-9">
                <h2 className="mb-3 flex items-center gap-3 text-xl font-bold">{t(shelf.title)}<Badge>{sourceName(shelf.provider)}</Badge></h2>
                <StaticTrackList items={shelf.tracks.slice(0, 10)} tracks={{ type: "list", tracks: shelf.tracks }} numbers="index" hideAlbum />
              </section>
            ) : (
              <Shelf key={shelf.provider + shelf.title} title={t(shelf.title)} action={<Badge>{sourceName(shelf.provider)}</Badge>}>
                {shelf.collections.map((c) => <CollectionCard key={c.providerRef} item={c} />)}
              </Shelf>
            ),
          )}
          {busy && <Loading label={t("Asking your sources…")} />}
          {!busy && !full.length && <Empty icon={<Compass strokeWidth={1.5} />} title={t("Nothing to show")} text={t("No source answered. Check your connection, or turn on more sources.")}>{manage}</Empty>}
        </>
      )}
    </>
  );
}
