// What both windows do before showing anything.

import { StrictMode, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import "./styles.css";
import { errorText } from "@/services/api";
import type { Startup } from "@/services/types";
import { initPlayer } from "@/stores/player";
import { initSettings } from "@/stores/settings";

export async function start(app: ReactNode, ready: (startup: Startup) => Promise<unknown>): Promise<void> {
  const root = createRoot(document.getElementById("root")!);
  try {
    const startup = await initSettings();
    await initPlayer(startup.player);
    root.render(<StrictMode>{app}</StrictMode>);
    await ready(startup);
  } catch (e) {
    console.error(e);
    root.render(
      <div className="selectable grid h-full place-items-center bg-base p-10 text-center">
        <div>
          <h1 className="text-xl font-bold">Undertone could not start</h1>
          <p className="mt-2 text-dim">{errorText(e)}</p>
        </div>
      </div>,
    );
  }
}
