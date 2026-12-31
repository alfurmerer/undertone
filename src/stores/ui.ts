import type { ReactNode } from "react";
import { create } from "zustand";
import type { Playlist, Track, Tracks } from "@/services/types";

export interface Toast {
  id: number;
  text: string;
  kind: "info" | "error";
  action?: { label: string; run: () => void };
}

export interface MenuItem {
  label: string;
  icon?: ReactNode;
  run?: () => void;
  danger?: boolean;
  disabled?: boolean;
  /** Opens a second list instead of doing something. */
  items?: MenuItem[];
}

/** Falsy entries are skipped, so conditions can be written in place. */
export type MenuEntry = MenuItem | "line" | "" | 0 | false | null | undefined;

export type Dialog =
  | { type: "playlist"; playlist?: Playlist; smart?: boolean; tracks?: Tracks }
  | { type: "tags"; tracks: Track[] }
  | { type: "download"; track: Track }
  | { type: "stream" }
  | { type: "duplicates" }
  | { type: "shortcuts" }
  | { type: "background" }
  | { type: "welcome" }
  | { type: "toggleKey" }
  | { type: "confirm"; title: string; text: string; action: string; danger?: boolean; run: () => void };

interface State {
  toasts: Toast[];
  menu: { x: number; y: number; items: MenuEntry[] } | null;
  dialog: Dialog | null;
  queueOpen: boolean;
  nowPlaying: boolean;
  /** The visualizer over the whole screen. */
  stage: boolean;
  fullscreen: boolean;
  scan: { done: number; total: number } | null;
  dropping: boolean;
}

export const useUi = create<State>(() => ({
  toasts: [],
  menu: null,
  dialog: null,
  queueOpen: false,
  nowPlaying: false, stage: false,
  fullscreen: false,
  scan: null,
  dropping: false,
}));

let nextToast = 1;

export function toast(text: string, kind: Toast["kind"] = "info", action?: Toast["action"]): void {
  const id = nextToast++;
  useUi.setState((s) => ({
    // The same problem reported twice is still one problem.
    toasts: [...s.toasts.filter((x) => x.text !== text), { id, text, kind, action }].slice(-4),
  }));
  setTimeout(() => dismissToast(id), kind === "error" ? 9000 : 4500);
}

export function dismissToast(id: number): void {
  useUi.setState((s) => ({ toasts: s.toasts.filter((x) => x.id !== id) }));
}

/** What had the focus before the menu took it. */
let focused: Element | null = null;

function show(x: number, y: number, items: MenuEntry[]): void {
  focused = document.activeElement;
  useUi.setState({ menu: { x, y, items } });
}

export const openMenu = (at: { clientX: number; clientY: number }, items: MenuEntry[]) => show(at.clientX, at.clientY, items);

/** Opens a menu under a button rather than at the pointer. */
export function openMenuBelow(element: Element, items: MenuEntry[]): void {
  const box = element.getBoundingClientRect();
  show(box.left, box.bottom + 6, items);
}

export function closeMenu(): void {
  if (!useUi.getState().menu) return;
  useUi.setState({ menu: null });
  if (focused instanceof HTMLElement) focused.focus({ preventScroll: true });
}
export const openDialog = (dialog: Dialog) => useUi.setState({ dialog });
export const closeDialog = () => useUi.setState({ dialog: null });

