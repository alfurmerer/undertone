import { ArrowLeft, ChevronRight } from "lucide-react";
import { type KeyboardEvent, useEffect, useLayoutEffect, useRef, useState } from "react";
import { closeMenu, type MenuEntry, type MenuItem, useUi } from "@/stores/ui";
import { usePhone } from "@/hooks/usePhone";
import { t } from "@/i18n";
import { cx } from "./base";

export function MenuLayer() {
  const menu = useUi((s) => s.menu);
  const phone = usePhone();
  useEffect(() => {
    if (!menu) return;
    window.addEventListener("blur", closeMenu);
    window.addEventListener("resize", closeMenu);
    return () => {
      window.removeEventListener("blur", closeMenu);
      window.removeEventListener("resize", closeMenu);
    };
  }, [menu]);
  if (!menu) return null;
  if (phone) return <Sheet key={menu.x + menu.y} entries={menu.items} />;
  return (
    <div
      className="fixed inset-0 z-60"
      onPointerDown={(e) => e.target === e.currentTarget && closeMenu()}
      onContextMenu={(e) => {
        e.preventDefault();
        closeMenu();
      }}
    >
      <List x={menu.x} y={menu.y} entries={menu.items} onLeave={closeMenu} />
    </div>
  );
}

/** On a phone a menu comes up from the bottom and fills with its submenus. */
function Sheet({ entries }: { entries: MenuEntry[] }) {
  const [inside, setInside] = useState<MenuItem | null>(null);
  const row = "flex h-12.5 w-full items-center gap-4 rounded-md px-4 text-left text-[16px] active:bg-hover disabled:opacity-40 [&>svg]:size-5 [&>svg]:shrink-0 [&>svg]:text-dim";
  return (
    <div className="fixed inset-0 z-60 flex flex-col justify-end bg-black/50" onClick={(e) => e.target === e.currentTarget && closeMenu()}>
      <div role="menu" className="popover rise-in max-h-[75dvh] overflow-y-auto overscroll-contain rounded-b-none! p-2 pb-[max(0.75rem,var(--safe-bottom))]">
        <div aria-hidden className="mx-auto mt-1 mb-2 h-1 w-9 rounded-full bg-line" />
        {inside && <button type="button" onClick={() => setInside(null)} className={cx(row, "font-semibold")}><ArrowLeft />{t("Back")}</button>}
        {tidy(inside?.items ?? entries).map((item, i) =>
          item === "line" ? (
            <hr key={i} className="mx-3 my-1.5 border-line" />
          ) : (
            <button
              key={`${inside?.label}${i}`}
              type="button"
              role="menuitem"
              disabled={item.disabled}
              onClick={() => {
                if (item.items) return setInside(item);
                closeMenu();
                item.run?.();
              }}
              className={cx(row, item.danger && "text-danger [&>svg]:text-danger!")}
            >
              {item.icon}
              <span className="min-w-0 flex-1 truncate">{item.label}</span>
              {item.items && <ChevronRight />}
            </button>
          ),
        )}
      </div>
    </div>
  );
}

/** Removes empty entries and lines with nothing on one side. */
function tidy(entries: MenuEntry[]): (MenuItem | "line")[] {
  const out: (MenuItem | "line")[] = [];
  for (const entry of entries) {
    if (!entry || (entry === "line" && (!out.length || out.at(-1) === "line"))) continue;
    out.push(entry);
  }
  if (out.at(-1) === "line") out.pop();
  return out;
}

function List({ x, y, entries, onLeave, flipTo }: { x: number; y: number; entries: MenuEntry[]; onLeave: () => void; flipTo?: number }) {
  const box = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState<{ left: number; top: number } | null>(null);
  const [open, setOpen] = useState<{ index: number; x: number; y: number; flipTo: number } | null>(null);
  const items = tidy(entries);

  useLayoutEffect(() => {
    const { offsetWidth: w, offsetHeight: h } = box.current!;
    const overflow = x + w > window.innerWidth - 8;
    setAt({
      left: Math.max(8, overflow ? (flipTo ?? x) - w : x),
      top: Math.max(8, Math.min(y, window.innerHeight - h - 8)),
    });
  }, [x, y, flipTo]);

  // Only once it is placed: something invisible cannot take the focus.
  const placed = at !== null;
  useLayoutEffect(() => {
    if (placed) box.current!.querySelector<HTMLElement>("button:not(:disabled)")?.focus({ preventScroll: true });
  }, [placed]);

  const expand = (index: number, button: HTMLElement) => {
    const r = button.getBoundingClientRect();
    setOpen({ index, x: r.right - 4, y: r.top - 6, flipTo: r.left + 4 });
  };
  const collapse = () => {
    setOpen(null);
    (box.current!.children[open!.index] as HTMLElement).focus({ preventScroll: true });
  };
  const onKeyDown = (e: KeyboardEvent) => {
    e.stopPropagation();
    const buttons = [...box.current!.querySelectorAll<HTMLButtonElement>(":scope > button:not(:disabled)")];
    const now = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "ArrowDown") buttons[(now + 1) % buttons.length]?.focus();
    else if (e.key === "ArrowUp") buttons[(now - 1 + buttons.length) % buttons.length]?.focus();
    else if (e.key === "ArrowRight") buttons[now]?.dataset.more !== undefined && buttons[now].click();
    else if (e.key === "Escape" || e.key === "ArrowLeft") onLeave();
    else if (e.key === "Tab") closeMenu();
    else return;
    e.preventDefault();
  };

  return (
    <div
      ref={box}
      role="menu"
      onKeyDown={onKeyDown}
      className={cx("popover pop-in fixed max-h-[min(70vh,520px)] min-w-52 max-w-80 overflow-y-auto p-1.5", !at && "invisible")}
      style={at ?? { left: 0, top: 0 }}
    >
      {items.map((item, i) =>
        item === "line" ? (
          <hr key={i} className="mx-2 my-1.5 border-line" />
        ) : (
          <button
            key={i}
            type="button"
            role="menuitem"
            disabled={item.disabled}
            data-more={item.items ? "" : undefined}
            aria-haspopup={item.items ? "menu" : undefined}
            onPointerEnter={(e) => (item.items ? expand(i, e.currentTarget) : setOpen(null))}
            onClick={(e) => {
              if (item.items) return expand(i, e.currentTarget);
              closeMenu();
              item.run?.();
            }}
            className={cx(
              "flex h-8.5 w-full items-center gap-3 rounded-sm px-2.5 text-left hover:bg-hover focus-visible:bg-hover focus-visible:outline-none disabled:opacity-40 [&>svg]:size-4 [&>svg]:shrink-0 [&>svg]:text-dim",
              item.danger && "text-danger [&>svg]:text-danger!",
              open?.index === i && "bg-hover",
            )}
          >
            {item.icon}
            <span className="min-w-0 flex-1 truncate">{item.label}</span>
            {item.items && <ChevronRight />}
          </button>
        ),
      )}
      {open && (items[open.index] as MenuItem | undefined)?.items && (
        <List x={open.x} y={open.y} flipTo={open.flipTo} entries={(items[open.index] as MenuItem).items!} onLeave={collapse} />
      )}
    </div>
  );
}
