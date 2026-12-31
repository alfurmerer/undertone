import { CircleAlert, Info, X } from "lucide-react";
import { t } from "@/i18n";
import { dismissToast, useUi } from "@/stores/ui";
import { IconButton } from "./base";

export function Toasts() {
  const toasts = useUi((s) => s.toasts);
  return (
    <div aria-live="polite" className="pointer-events-none fixed inset-x-0 bottom-28 z-70 max-[699px]:bottom-[calc(9.5rem+var(--safe-bottom))] flex flex-col items-center gap-2 px-4">
      {toasts.map((x) => (
        <div key={x.id} className="popover pop-in pointer-events-auto flex max-w-xl items-center gap-3 rounded-full! py-1.5 pr-1.5 pl-4">
          {x.kind === "error" ? <CircleAlert className="size-4.5 shrink-0 text-danger" /> : <Info className="size-4.5 shrink-0 text-accent" />}
          <span className="selectable py-1">{x.text}</span>
          {x.action && (
            <button
              type="button"
              className="shrink-0 rounded-full px-3 py-1 font-semibold text-accent hover:bg-hover"
              onClick={() => {
                x.action!.run();
                dismissToast(x.id);
              }}
            >
              {x.action.label}
            </button>
          )}
          <IconButton size={28} label={t("Dismiss")} onClick={() => dismissToast(x.id)}>
            <X className="size-4" />
          </IconButton>
        </div>
      ))}
    </div>
  );
}
