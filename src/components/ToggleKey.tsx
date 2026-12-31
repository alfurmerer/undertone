// Choosing the key that shows and hides the floating panels.

import { useEffect, useState } from "react";
import { t } from "@/i18n";
import { api } from "@/services/api";
import { patchAppearance, useSettings } from "@/stores/settings";
import { keyFrom, keyName } from "@/themes/islands";
import { cx } from "./base";

/** Waits for a key and keeps it once Windows has agreed. */
export function KeyField({ large, onChosen }: { large?: boolean; onChosen?: (key: string) => void }) {
  const key = useSettings((s) => s.appearance.islands.key);
  const [listening, setListening] = useState(!!large);
  const [refused, setRefused] = useState(false);

  useEffect(() => {
    if (!listening) return;
    let chosen = false;
    // The old key would hide the app instead of arriving here.
    void api.holdToggleKey("").catch(() => undefined);
    const onKey = (e: KeyboardEvent) => {
      // Tab and Escape keep their meaning, or there would be no way out.
      if (e.code === "Tab" || (e.code === "Escape" && !e.ctrlKey && !e.altKey)) {
        if (!large) setListening(false);
        return;
      }
      if (["Enter", "NumpadEnter", "Space"].includes(e.code) && !e.ctrlKey && !e.altKey) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      const pressed = keyFrom(e);
      if (!pressed || e.repeat) return;
      api.holdToggleKey(pressed).then(
        () => {
          chosen = true;
          setRefused(false);
          patchAppearance({ islands: { key: pressed, asked: true } });
          onChosen?.(pressed);
          setListening(false);
        },
        () => setRefused(true),
      );
    };
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      if (!chosen) void api.holdToggleKey(useSettings.getState().appearance.islands.key).catch(() => undefined);
    };
  }, [listening]);

  return (
    <div className={large ? "" : "text-right"}>
      <button
        type="button"
        aria-label={t("Toggle key")}
        onClick={() => setListening(true)}
        onBlur={() => !large && setListening(false)}
        className={cx("field min-w-44 text-center font-semibold", large && "h-20! w-full text-xl", listening && "text-accent")}
      >
        {listening ? t("Press a key…") : key ? keyName(key) : t("Choose a key")}
      </button>
      {refused && <p role="alert" className={cx("mt-2 text-[13px] text-danger", !large && "max-w-64")}>{t("That key is taken, or needed for writing. Try F8, or add Ctrl or Alt.")}</p>}
    </div>
  );
}
