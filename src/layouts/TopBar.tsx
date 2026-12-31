import { getCurrentWindow } from "@tauri-apps/api/window";
import { ArrowLeft, ArrowRight, Menu, Minus, PictureInPicture2, Search, Square, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { cx, IconButton } from "@/components/base";
import { t, useLanguage } from "@/i18n";
import { api } from "@/services/api";
import { back, currentVisit, forward, go, useNav } from "@/stores/nav";
import { act } from "@/stores/player";
import { isMobile, useSettings } from "@/stores/settings";
import { openMenuBelow } from "@/stores/ui";
import { PAGE_INFO } from "./Sidebar";

export function TopBar() {
  useLanguage();
  const { index, visits } = useNav();
  const { sidebar, sidebarOrder } = useSettings((s) => s.appearance);
  return (
    <header data-tauri-drag-region className="flex h-11 shrink-0 items-center gap-1 pl-1">
      {sidebar === "hidden" && (
        <IconButton
          label={t("Pages")}
          onClick={(e) =>
            openMenuBelow(
              e.currentTarget,
              sidebarOrder.map((id) => {
                const Icon = PAGE_INFO[id].icon;
                return { label: t(PAGE_INFO[id].name), icon: <Icon />, run: () => go({ page: id }) };
              }),
            )
          }
        >
          <Menu className="size-4.5" />
        </IconButton>
      )}
      <IconButton label={t("Back")} disabled={index === 0} onClick={back}><ArrowLeft className="size-4.5" /></IconButton>
      <IconButton label={t("Forward")} disabled={index >= visits.length - 1} onClick={forward}><ArrowRight className="size-4.5" /></IconButton>
      <QuickSearch />
      <div data-tauri-drag-region className="h-full flex-1" />
      {!isMobile() && <IconButton label={t("Mini player")} onClick={() => act(api.toggleMiniPlayer())}><PictureInPicture2 className="size-4.5" /></IconButton>}
      <WindowButtons />
    </header>
  );
}

/** The search box that is always there. Typing in it opens the search page. */
export function QuickSearch({ wide }: { wide?: boolean }) {
  const visit = useNav((s) => currentVisit(s));
  const shown = visit.view.page === "search" ? (visit.view.query ?? "") : "";
  const [text, setText] = useState(shown);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => setText(shown), [shown, visit.key]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey && (e.key === "k" || e.key === "f")) || (e.key === "/" && !isTyping(e.target))) {
        e.preventDefault();
        input.current?.select();
        input.current?.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  const change = (value: string) => {
    setText(value);
    const { view, key } = currentVisit(useNav.getState());
    if (view.page === "search") {
      useNav.setState((s) => ({ visits: s.visits.map((v) => (v.key === key ? { ...v, scroll: 0, view: { ...view, query: value } } : v)) }));
    } else if (value) go({ page: "search", query: value });
  };
  return (
    <label className={cx("relative ml-1 block", wide ? "mr-2 flex-1" : "w-72 max-w-[38vw]")}>
      <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-faint" />
      <input
        ref={input}
        type="search"
        value={text}
        spellCheck={false}
        placeholder={t("Search songs, artists, albums")}
        aria-label={t("Search")}
        onChange={(e) => change(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && text.trim()) act(api.rememberSearch(text));
          if (e.key === "Escape") e.currentTarget.blur();
        }}
        className="field w-full rounded-full! pl-9! [&::-webkit-search-cancel-button]:hidden"
      />
      {text && (
        <button type="button" aria-label={t("Clear search")} onClick={() => { change(""); input.current?.focus(); }} className="absolute top-1/2 right-2 grid size-6 -translate-y-1/2 place-items-center rounded-full text-faint hover:text-text">
          <X className="size-3.5" />
        </button>
      )}
    </label>
  );
}

export function isTyping(target: EventTarget | null): boolean {
  const e = target as HTMLElement | null;
  return !!e && (e.tagName === "TEXTAREA" || e.tagName === "SELECT" || (e.tagName === "INPUT" && (e as HTMLInputElement).type !== "range"));
}

export function WindowButtons() {
  // Floating panels have no size of their own to enlarge.
  const islands = useSettings((s) => s.appearance.interface === "islands");
  if (isMobile()) return null;
  const window = getCurrentWindow();
  const buttons = [
    { label: t("Minimize"), icon: <Minus className="size-4" />, run: () => window.minimize() },
    { label: t("Maximize"), icon: <Square className="size-3" />, run: () => window.toggleMaximize(), max: true },
    { label: t("Close"), icon: <X className="size-4" />, run: () => window.close(), close: true },
  ].filter((b) => !islands || !b.max);
  return (
    <div className="ml-1 flex h-full">
      {buttons.map((b) => (
        <button
          key={b.label}
          type="button"
          tabIndex={-1}
          title={b.label}
          aria-label={b.label}
          onClick={() => void b.run()}
          className={cx("grid h-full w-11 place-items-center rounded-md text-dim transition-colors", b.close ? "hover:bg-[#d13438] hover:text-white" : "hover:bg-hover hover:text-text")}
        >
          {b.icon}
        </button>
      ))}
    </div>
  );
}
