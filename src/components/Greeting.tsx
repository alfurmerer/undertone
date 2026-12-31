// The welcome on top of Home.

import { PenLine } from "lucide-react";
import { useEffect, useState } from "react";
import { t, useLanguage } from "@/i18n";
import { FONTS, fontFamily, greeting, say } from "@/services/welcome";
import { useSettings } from "@/stores/settings";
import { openDialog } from "@/stores/ui";
import type { Welcome } from "@/themes/appearance";
import { cx, IconButton } from "./base";

const SIZES: Record<Welcome["size"], string> = {
  small: "text-[28px]",
  medium: "text-[clamp(1.9rem,3.4vw,2.7rem)]",
  large: "text-[clamp(2.3rem,5.6vw,4.4rem)]",
};

/** Loads the chosen font and returns its name for CSS. */
export function useWelcomeFont(w: Welcome): string {
  useEffect(() => {
    void FONTS.find((f) => f.id === w.font)?.load?.().catch(() => undefined);
  }, [w.font]);
  return fontFamily(w);
}

export function GreetingText({ welcome, className }: { welcome: Welcome; className?: string }) {
  useLanguage();
  const family = useWelcomeFont(welcome);
  return (
    <h1 className={cx("leading-[1.12] font-bold tracking-tight text-balance break-words", SIZES[welcome.size], welcome.font === "instrument" && "font-normal!", className)} style={{ fontFamily: family }}>
      {say(greeting(welcome), welcome.name)}
    </h1>
  );
}

export function Greeting() {
  const language = useLanguage();
  const welcome = useSettings((s) => s.appearance.welcome);
  // Someone who leaves Home open all day is greeted anew as the day goes on.
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const timer = setInterval(() => !document.hidden && setNow(new Date()), 5 * 60_000);
    return () => clearInterval(timer);
  }, []);
  return (
    <header className="group/hello mb-6 flex items-start justify-between gap-4 pt-1">
      <div className="min-w-0">
        {welcome.date && <p className="mb-1 text-[13px] font-medium text-dim first-letter:uppercase">{now.toLocaleDateString(language, { weekday: "long", day: "numeric", month: "long" })}</p>}
        <GreetingText welcome={welcome} />
      </div>
      <IconButton label={t("Change the welcome")} onClick={() => openDialog({ type: "welcome" })} className="mt-1 opacity-60 group-hover/hello:opacity-100 focus-visible:opacity-100"><PenLine className="size-4.5" /></IconButton>
    </header>
  );
}
