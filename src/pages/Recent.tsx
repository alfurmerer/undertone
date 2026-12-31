import { Clock3 } from "lucide-react";
import { Button, Empty } from "@/components/base";
import { PageTitle } from "@/components/page";
import { TrackList } from "@/components/TrackList";
import { usePaged } from "@/hooks/usePaged";
import { t } from "@/i18n";
import { api } from "@/services/api";
import { ago } from "@/services/format";
import type { Track, Tracks } from "@/services/types";
import { useLibrary } from "@/stores/library";
import { act } from "@/stores/player";
import { useSettings } from "@/stores/settings";
import { openDialog } from "@/stores/ui";

const RECENT: Tracks = { type: "recent" };
const when = (x: Track) => (x.lastPlayedAt ? ago(x.lastPlayedAt) : "");

export default function Recent() {
  const version = useLibrary((s) => s.version);
  const kept = useSettings((s) => s.settings.privacy.savePlayHistory);
  const songs = usePaged("recent", version, (offset, limit) => api.recent(offset, limit));
  return (
    <>
      <PageTitle
        actions={
          !!songs.total && (
            <Button
              look="ghost"
              onClick={() =>
                openDialog({
                  type: "confirm",
                  title: t("Clear your listening history?"),
                  text: t("This also resets play counts and statistics. It cannot be undone."),
                  action: t("Clear history"),
                  danger: true,
                  run: () => act(api.clearPlayHistory()),
                })
              }
            >
              {t("Clear history")}
            </Button>
          )
        }
      >
        {t("Recently Played")}
      </PageTitle>
      {songs.total === 0 && <Empty icon={<Clock3 strokeWidth={1.5} />} title={t("Nothing played yet")} text={kept ? t("Songs show up here after you listen to them for a while.") : t("Your listening history is turned off in Settings, under Privacy.")} />}
      {!!songs.total && <TrackList total={songs.total} item={songs.item} need={songs.need} tracks={RECENT} detail={when} showSource />}
    </>
  );
}
