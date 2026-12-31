import { getCurrentWebview } from "@tauri-apps/api/webview";
import { FolderDown } from "lucide-react";
import { lazy, Suspense, useEffect } from "react";
import { cx } from "@/components/base";
import { DialogLayer } from "@/components/dialogs";
import { EmbedLayer, EmbedSlot } from "@/components/Embed";
import { MenuLayer } from "@/components/Menu";
import { Toasts } from "@/components/Toasts";
import { usePhone } from "@/hooks/usePhone";
import { useShine } from "@/hooks/useShine";
import { useShortcuts } from "@/hooks/useShortcuts";
import { plural, t, useLanguage } from "@/i18n";
import { Backdrop } from "@/layouts/Backdrop";
import { Islands, keepWindow } from "@/layouts/Islands";
import { PageView } from "@/layouts/PageView";
import { PhoneShell } from "@/layouts/Phone";
import { PlayerBar } from "@/layouts/PlayerBar";
import { QueuePanel } from "@/layouts/QueuePanel";
import { Sidebar } from "@/layouts/Sidebar";
import { TopBar } from "@/layouts/TopBar";
import { api, errorText } from "@/services/api";
import { usePlayer } from "@/stores/player";
import { isMobile, useSettings } from "@/stores/settings";
import { toast, useUi } from "@/stores/ui";

const NowPlaying = lazy(() => import("@/pages/NowPlaying"));

export function App() {
  useLanguage();
  useShortcuts();
  useFileDrop();
  const phone = usePhone();
  const { sidebar, interface: material } = useSettings((s) => s.appearance);
  const glass = material === "glass";
  const islands = material === "islands" && !isMobile();
  useShine(material !== "classic");
  const embedded = usePlayer((s) => s.embed !== null);
  const { queueOpen, nowPlaying, dropping } = useUi();
  return (
    <>
      {!islands && <Backdrop />}
      {islands ? <Islands /> : phone ? <PhoneShell /> : (
      <div className={cx("flex h-full flex-col gap-2.5 p-2.5 pt-[max(0.625rem,var(--safe-top))] pb-[max(0.625rem,var(--safe-bottom))]", glass && "gap-3! p-3!")}>
        <div className="flex min-h-0 flex-1 gap-2.5">
          {sidebar !== "hidden" && <Sidebar />}
          <div className={cx("flex min-w-0 flex-1 flex-col", glass && "glass pane overflow-hidden")}>
            <TopBar />
            <PageView />
          </div>
          {/* The song's own player needs the width; the queue fills the rest. */}
          {(queueOpen || embedded) && (
            <div className={cx("flex shrink-0 flex-col gap-2.5", embedded ? "w-91" : "w-80", "max-[959px]:w-62")}>
              {embedded && <EmbedSlot className="h-52 shrink-0" />}
              <QueuePanel />
            </div>
          )}
        </div>
        <PlayerBar />
      </div>
      )}
      {nowPlaying && <Suspense>{islands ? <div className="contents" onMouseDown={keepWindow}><NowPlaying /></div> : <NowPlaying />}</Suspense>}
      {phone && !islands && queueOpen && <QueuePanel />}
      {dropping && (
        <div className="pop-in pointer-events-none fixed inset-3 z-50 grid place-items-center rounded-xl border-2 border-dashed border-accent bg-base/80">
          <div className="text-center">
            <FolderDown className="mx-auto size-10 text-accent" strokeWidth={1.5} />
            <p className="mt-3 text-xl font-bold">{t("Drop to add to your library")}</p>
          </div>
        </div>
      )}
      <EmbedLayer />
      <DialogLayer />
      <MenuLayer />
      <Toasts />
    </>
  );
}

/** Files and folders dropped on the window join the library. */
function useFileDrop() {
  useEffect(() => {
    const stop = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === "enter") useUi.setState({ dropping: payload.paths.length > 0 });
      else if (payload.type === "leave") useUi.setState({ dropping: false });
      else if (payload.type === "drop") {
        useUi.setState({ dropping: false });
        if (!payload.paths.length) return;
        api.importPaths(payload.paths).then(
          (ids) =>
            ids.length
              ? toast(plural(ids.length, "Added {n} song.", "Added {n} songs."), "info", { label: t("Play"), run: () => void api.play({ type: "ids", ids }) })
              : toast(t("No music files were found there."), "error"),
          (e) => toast(errorText(e), "error"),
        );
      }
    });
    return () => void stop.then((f) => f());
  }, []);
}
