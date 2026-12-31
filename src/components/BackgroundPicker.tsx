// Every background as a small picture. Used in Settings and in its own dialog.

import { Check } from "lucide-react";
import type { CSSProperties, ReactNode } from "react";
import { t } from "@/i18n";
import { coverUrl } from "@/services/format";
import { usePlayer } from "@/stores/player";
import { patchAppearance, useSettings } from "@/stores/settings";
import { type Appearance, BLACK, DEFAULTS, SCENES, VISUALIZERS } from "@/themes/appearance";
import { baseColor } from "@/themes/apply";
import { useStills } from "@/visualizers/stills";
import { cx } from "./base";

const STYLES = [...SCENES, ...VISUALIZERS].map((s) => s.id);

export function BackgroundPicker() {
  const a = useSettings((s) => s.appearance);
  const art = usePlayer((s) => s.track?.art ?? null);
  const pictures = useStills(STYLES);
  const picture = (id: string): CSSProperties => (pictures[id] ? { backgroundImage: `url("${pictures[id]}")` } : {});
  const color = a.backgroundColor === BLACK ? DEFAULTS.backgroundColor : a.backgroundColor;
  // The colour as it will show, which the theme has a say in.
  const shown = baseColor({ ...a, backgroundColor: color });
  const cover = coverUrl(art, "s");
  const black = a.background === "plain" && a.backgroundColor === BLACK;
  // Leaving "All black" takes its colour along, or everything after it
  // would stay black.
  const choose = (patch: Partial<Appearance>) => patchAppearance({ backgroundColor: color, ...patch });

  return (
    <div role="radiogroup" aria-label={t("Background")} className="space-y-5">
      <Tiles title={t("Simple")}>
        {/* Black needs the dark theme, or its text could not be read. */}
        <Tile name={t("All black")} on={black} style={{ background: BLACK }} onClick={() => patchAppearance({ background: "plain", backgroundColor: BLACK, theme: "dark" })} />
        <Tile name={t("One color")} on={a.background === "plain" && !black} style={{ background: shown }} onClick={() => choose({ background: "plain" })} />
        <Tile name={t("Gradient")} on={a.background === "gradient"} style={{ background: `radial-gradient(70% 70% at 20% 15%, ${a.gradient[0]}, transparent), radial-gradient(70% 75% at 85% 90%, ${a.gradient[1]}, transparent), ${shown}` }} onClick={() => choose({ background: "gradient" })} />
        <Tile name={t("Cover art")} on={a.background === "artwork"} style={cover ? { backgroundImage: `url("${cover}")`, filter: "blur(6px) saturate(1.4)", transform: "scale(1.2)" } : { background: `linear-gradient(120deg, ${a.accent}, ${shown})`, filter: "blur(4px)" }} onClick={() => choose({ background: "artwork" })} />
      </Tiles>
      <Tiles title={t("Scenes")}>
        {SCENES.map((s) => (
          <Tile key={s.id} name={t(s.name)} on={a.background === "scene" && a.backgroundScene === s.id} style={picture(s.id)} onClick={() => choose({ background: "scene", backgroundScene: s.id })} />
        ))}
      </Tiles>
      <Tiles title={t("Moves with the music")}>
        {VISUALIZERS.map((v) => (
          <Tile key={v.id} name={t(v.name)} on={a.background === "reactive" && a.backgroundVisualizer === v.id} style={picture(v.id)} onClick={() => choose({ background: "reactive", backgroundVisualizer: v.id })} />
        ))}
      </Tiles>
    </div>
  );
}

function Tiles({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div>
      <p className="mb-2 text-[13px] font-semibold text-dim">{title}</p>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(112px,1fr))] gap-3">{children}</div>
    </div>
  );
}

function Tile({ name, on, style, onClick }: { name: string; on: boolean; style: CSSProperties; onClick: () => void }) {
  return (
    <button type="button" role="radio" aria-checked={on} onClick={onClick} className="group/tile text-left text-[13px] font-medium">
      <span className={cx("relative mb-1.5 block aspect-[8/5] overflow-hidden rounded-md border-2 bg-raised transition-colors", on ? "border-accent" : "border-line group-hover/tile:border-faint")}>
        <span className="absolute inset-0 bg-cover bg-center" style={style} />
        {on && <span className="absolute right-1.5 bottom-1.5 grid size-5 place-items-center rounded-full bg-accent text-ink"><Check className="size-3.5" strokeWidth={3} /></span>}
      </span>
      <span className={cx(on ? "text-text" : "text-dim")}>{name}</span>
    </button>
  );
}
