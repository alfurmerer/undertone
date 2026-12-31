import { Heart } from "lucide-react";
import { AlbumCard, ArtistCard, CollectionCard, PlaylistCard } from "@/components/Card";
import { Empty } from "@/components/base";
import { PageTitle, Tabs } from "@/components/page";
import { useAsync } from "@/hooks/useAsync";
import { t } from "@/i18n";
import { api } from "@/services/api";
import { useLibrary } from "@/stores/library";
import { setTab } from "@/stores/nav";
import { SongList } from "./Library";

type Tab = "songs" | "albums" | "artists" | "playlists";

export default function Favorites({ tab }: { tab: string }) {
  const version = useLibrary((s) => s.version);
  const playlists = useLibrary((s) => s.playlists).filter((p) => p.favorite);
  const lists = useAsync(() => api.favoriteLists(), [version]);
  const of = (kinds: string[]) => (lists.data?.collections ?? []).filter((c) => kinds.includes(c.kind)).map((c) => <CollectionCard key={c.provider + c.providerRef} item={c} showSource />);
  const cards = {
    albums: [...(lists.data?.albums ?? []).map((a) => <AlbumCard key={a.id} album={a} />), ...of(["album"])],
    artists: [...(lists.data?.artists ?? []).map((a) => <ArtistCard key={a.id} artist={a} />), ...of(["artist"])],
    playlists: [...playlists.map((p) => <PlaylistCard key={p.id} playlist={p} />), ...of(["playlist", "podcast"])],
  };
  const none = <Empty icon={<Heart strokeWidth={1.5} />} title={t("No favorites here yet")} text={t("Press the heart on anything you want to find again.")} />;
  return (
    <>
      <PageTitle>{t("Favorites")}</PageTitle>
      <Tabs<Tab>
        value={tab as Tab}
        onChange={setTab}
        tabs={[{ id: "songs", name: t("Songs") }, { id: "albums", name: t("Albums") }, { id: "artists", name: t("Artists") }, { id: "playlists", name: t("Playlists and podcasts") }]}
      />
      {tab === "songs" ? (
        <SongList base={{ favorites: true }} empty={none} />
      ) : cards[tab as "albums"].length ? (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-5">{cards[tab as "albums"]}</div>
      ) : (
        lists.data && none
      )}
    </>
  );
}
