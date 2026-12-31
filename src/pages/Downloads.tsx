import { ArrowDownToLine, CircleAlert, Ellipsis, FolderOpen, Pause, Play, RotateCw, X } from "lucide-react";
import { Badge, Button, Cover, Empty, IconButton } from "@/components/base";
import { joined, PageTitle } from "@/components/page";
import { useAsync } from "@/hooks/useAsync";
import { t } from "@/i18n";
import { api } from "@/services/api";
import { ago, bytes } from "@/services/format";
import type { Download } from "@/services/types";
import { isActive, sourceName, useTransfers } from "@/stores/library";
import { go } from "@/stores/nav";
import { act, playTracks } from "@/stores/player";
import { isMobile } from "@/stores/settings";
import { openDialog, openMenu } from "@/stores/ui";

const HISTORY = 200;

export default function Downloads() {
  const version = useTransfers((s) => s.version);
  const waiting = useTransfers((s) => s.waiting);
  const lists = useAsync(async () => {
    const [done, folder] = await Promise.all([api.downloads(true, 0, HISTORY), api.downloadDirectory()]);
    return { done, folder };
  }, [version]);
  const data = lists.data;
  if (!data) return null;
  const { done, folder } = data;
  const active = waiting.some(isActive);
  return (
    <>
      <PageTitle
        actions={
          <>
            {waiting.length > 0 &&
              (active ? (
                <Button icon={<Pause className="size-4" />} onClick={() => act(api.pauseDownloads())}>{t("Pause all")}</Button>
              ) : (
                <Button icon={<Play className="size-4" />} onClick={() => act(api.resumeDownloads())}>{t("Resume all")}</Button>
              ))}
            {!isMobile() && <Button look="ghost" icon={<FolderOpen className="size-4" />} onClick={() => act(api.reveal({ path: folder }))}>{t("Open folder")}</Button>}
          </>
        }
      >
        {t("Downloads")}
      </PageTitle>
      {waiting.length + done.total === 0 && (
        <Empty icon={<ArrowDownToLine strokeWidth={1.5} />} title={t("No downloads yet")} text={t("Songs that their source offers for download show a download button. Many on Audius and the Internet Archive do.")}>
          <Button onClick={() => go({ page: "discover" })}>{t("Browse free music")}</Button>
        </Empty>
      )}
      {waiting.length > 0 && <ul className="mb-9 space-y-2">{waiting.map((d) => <Active key={d.id} d={d} />)}</ul>}
      {done.total > 0 && (
        <section>
          <header className="mb-2 flex items-center justify-between">
            <h2 className="text-xl font-bold">{t("Finished")}</h2>
            <Button
              look="ghost"
              onClick={() => openDialog({ type: "confirm", title: t("Clear the download history?"), text: t("The downloaded files stay where they are."), action: t("Clear history"), run: () => act(api.clearDownloadHistory()) })}
            >
              {t("Clear history")}
            </Button>
          </header>
          <ul>
            {done.items.map((d) => (
              <li
                key={d.id}
                className="group flex h-14 items-center gap-3 rounded-md px-3 hover:bg-raised"
                onDoubleClick={() => playTracks({ type: "list", tracks: [d.track] })}
                onContextMenu={(e) => {
                  e.preventDefault();
                  openMenu(e, menu(d));
                }}
              >
                <Cover art={d.track.art} size="s" className="size-10 rounded-sm" />
                <span className="min-w-0 flex-1">
                  <span className="block truncate font-medium">{d.track.title}</span>
                  <span className="block truncate text-[13px] text-dim">{d.track.artist}</span>
                </span>
                <Badge strong={d.lossless}>{joined(d.format, d.total && bytes(d.total))}</Badge>
                <span className="w-28 text-right text-[13px] text-dim">{d.finishedAt && ago(d.finishedAt)}</span>
                <IconButton size={30} label={t("More")} onClick={(e) => openMenu(e, menu(d))}><Ellipsis className="size-4" /></IconButton>
              </li>
            ))}
          </ul>
          {done.total > HISTORY && <p className="mt-3 px-3 text-dim">{t("Showing the latest {n}.", { n: HISTORY })}</p>}
        </section>
      )}
    </>
  );
}

const menu = (d: Download) => [
  { label: t("Play"), icon: <Play />, run: () => playTracks({ type: "list", tracks: [d.track] }) },
  !isMobile() && d.path && { label: t("Show in folder"), icon: <FolderOpen />, run: () => act(api.reveal({ path: d.path! })) },
  { label: t("Remove from this list"), icon: <X />, run: () => act(api.removeDownload(d.id)) },
];

function Active({ d }: { d: Download }) {
  const live = useTransfers((s) => s.running[d.id]);
  const running = d.status === "running";
  const received = running && live ? live.received : d.received;
  const total = (running && live?.total) || d.total;
  const left = running && live?.bytesPerSec && total ? (total - received) / live.bytesPerSec : null;
  const state = {
    queued: t("Waiting"),
    paused: t("Paused"),
    failed: d.error ?? t("Failed"),
    done: "",
    running: joined(
      total ? `${bytes(received)} / ${bytes(total)}` : bytes(received),
      live && live.bytesPerSec > 0 && `${bytes(live.bytesPerSec)}/s`,
      left !== null && left > 1 && t("{n} s left", { n: Math.round(left) }),
    ),
  }[d.status];
  return (
    <li className="glass flex items-center gap-4 rounded-lg! p-3">
      <Cover art={d.track.art} size="s" className="size-12 rounded-sm" />
      <div className="min-w-0 flex-1">
        <p className="flex items-center gap-2">
          <span className="truncate font-semibold">{d.track.title}</span>
          <span className="truncate text-dim">{joined(d.track.artist, sourceName(d.track.provider))}</span>
        </p>
        <div role="progressbar" aria-valuenow={total ? Math.round((received / total) * 100) : undefined} aria-label={d.track.title} className="my-1.5 h-1 overflow-hidden rounded-full bg-line">
          <div className={d.status === "failed" ? "h-full bg-danger" : "h-full rounded-full bg-accent transition-[width]"} style={{ width: total ? `${(received / total) * 100}%` : running ? "15%" : 0 }} />
        </div>
        <p className="flex items-center gap-1.5 truncate text-[13px] text-dim tabular-nums">
          {d.status === "failed" && <CircleAlert className="size-3.5 shrink-0 text-danger" />}
          {state}
        </p>
      </div>
      {d.format && <Badge strong={d.lossless}>{d.format}</Badge>}
      <div className="flex">
        {isActive(d) ? (
          <IconButton label={t("Pause")} onClick={() => act(api.pauseDownload(d.id))}><Pause className="size-4.5" /></IconButton>
        ) : (
          <IconButton label={d.status === "failed" ? t("Try again") : t("Resume")} onClick={() => act(api.resumeDownload(d.id))}>
            {d.status === "failed" ? <RotateCw className="size-4.5" /> : <Play className="size-4.5" />}
          </IconButton>
        )}
        <IconButton label={t("Cancel download")} onClick={() => act(api.removeDownload(d.id))}><X className="size-4.5" /></IconButton>
      </div>
    </li>
  );
}
