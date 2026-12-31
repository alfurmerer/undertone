// What the Android app around the page provides, and what it asks for.

import { back, useNav } from "@/stores/nav";
import { closeDialog, closeMenu, useUi } from "@/stores/ui";

interface Host {
  /** Room taken by the system bars, the notch and the keyboard: "top,bottom" in CSS pixels. */
  insets(): string;
  /** Whether a website in a frame can be kept from posing as the app. */
  tellsFramesApart(): boolean;
}

declare global {
  interface Window {
    UndertonePhone?: Host;
    /** Closes the topmost thing or goes back a page; false when there is nothing left to close. */
    undertoneBack?: () => boolean;
  }
}

/** Whether another website may be shown in a frame. Not on very old Android web views. */
export const mayFrame = (): boolean => window.UndertonePhone?.tellsFramesApart() ?? true;

function applyInsets(): void {
  const [top, bottom] = (window.UndertonePhone?.insets() ?? "0,0").split(",");
  document.documentElement.style.setProperty("--inset-top", `${Number(top) || 0}px`);
  document.documentElement.style.setProperty("--inset-bottom", `${Number(bottom) || 0}px`);
}

export function initPhone(): void {
  if (window.UndertonePhone) {
    applyInsets();
    window.addEventListener("insets", applyInsets);
  }
  window.undertoneBack = () => {
    const { menu, dialog, stage, queueOpen, nowPlaying } = useUi.getState();
    if (menu) closeMenu();
    else if (dialog) closeDialog();
    else if (stage) useUi.setState({ stage: false });
    else if (queueOpen) useUi.setState({ queueOpen: false });
    else if (nowPlaying) useUi.setState({ nowPlaying: false });
    else if (useNav.getState().index > 0) back();
    else return false;
    return true;
  };
}
