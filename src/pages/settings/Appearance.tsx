import { ArrowDown, ArrowUp, Check, Eye, EyeOff, RotateCcw, Trash2, X } from "lucide-react";
import type { ReactNode } from "react";
import { BackgroundPicker } from "@/components/BackgroundPicker";
import { Button, cx, IconButton, Range, Segmented, Select } from "@/components/base";
import { SavePreset } from "@/components/SavePreset";
import { t } from "@/i18n";
import { PAGE_INFO } from "@/layouts/Sidebar";
import { api } from "@/services/api";
import { act } from "@/stores/player";
import { chooseInterface, deletePreset, isMobile, patchAppearance, resetAppearance, useSettings } from "@/stores/settings";
import { openDialog } from "@/stores/ui";
import { BUILT_IN, type HomeSection, type Interface, type PageId, VISUALIZERS } from "@/themes/appearance";
import { KeyField } from "@/components/ToggleKey";
import { useStills } from "@/visualizers/stills";
import { Group, Row, Toggle } from "./parts";
import { WelcomeRows } from "./Welcome";

const ACCENTS = ["#74d8c4", "#8fd0ff", "#a7b8ff", "#f2a7c3", "#ff9d66", "#f3cf6b", "#a8d672", "#e9ecec"];

export function AppearanceSettings() {
  const a = useSettings((s) => s.appearance);
  const islands = a.interface === "islands" && !isMobile();
  // The other interface's look and the listener's name are not part of this one.
  const { kept: _, welcome: __, islands: ___, ...saved } = useSettings((s) => s.settings.appearance);
  const presets = useSettings((s) => s.presets).filter((p) => p.kind === "look");
  const effect = (key: keyof typeof a.effects, name: string, text?: string) => (
    <Toggle name={name} text={text} on={a.effects[key]} onChange={(on) => patchAppearance({ effects: { [key]: on } })} />
  );
  const styles = VISUALIZERS.map((v) => ({ id: v.id, name: t(v.name) }));

  return (
    <>
      <section className="mb-8">
        <h2 className="text-lg font-bold">{t("Interface")}</h2>
        <p className="mt-0.5 max-w-prose text-dim">{t("Each one remembers its own colors and background.")}</p>
        <div role="radiogroup" aria-label={t("Interface")} className={cx("mt-3 grid gap-3", isMobile() ? "grid-cols-2" : "grid-cols-3")}>
          <Material id="glass" name={t("Liquid Glass")} text={t("Frosted panes floating over a slow, silver fluid.")} />
          <Material id="classic" name={t("Classic")} text={t("The original look: calm, flat panels.")} />
          {!isMobile() && <Material id="islands" name={t("Floating Islands")} text={t("No window at all: every panel floats on your desktop, where you put it.")} />}
        </div>
        {islands && (
          <div className="glass mt-3 divide-y divide-line rounded-lg!">
            <Row name={t("Toggle key")} text={t("Shows and hides Undertone from any program.")}>
              <KeyField />
              {a.islands.key && <IconButton size={32} label={t("Remove the key")} onClick={() => patchAppearance({ islands: { key: "" } })}><X className="size-4" /></IconButton>}
            </Row>
            <Toggle name={t("Stay in front of other windows")} on={a.islands.onTop} onChange={(onTop) => patchAppearance({ islands: { onTop } })} />
            <Row name={t("Position of the panels")} text={t("Drag a panel by its top edge to move it, and by its corner to resize it.")}>
              <Button icon={<RotateCcw className="size-4" />} onClick={() => patchAppearance({ islands: { places: { side: [], main: [], queue: [], player: [] } } })}>{t("Put them back")}</Button>
            </Row>
          </div>
        )}
      </section>
      <section className="mb-8">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="text-lg font-bold">{t("Looks")}</h2>
          <div className="flex gap-2">
            <Button
              look="ghost"
              icon={<RotateCcw className="size-4" />}
              onClick={() => openDialog({ type: "confirm", title: t("Return to the original look?"), text: t("Your saved looks are kept."), action: t("Reset"), run: resetAppearance })}
            >
              {t("Reset")}
            </Button>
            <SavePreset kind="look" data={saved} label={t("Save this look")} />
          </div>
        </div>
        <div className="mt-3 grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-3">
          {BUILT_IN.map((b) => <Look key={b.name} name={b.name} swatch={b.swatch} onClick={() => patchAppearance(b.look)} />)}
          {presets.map((p) => {
            const data = p.data as { backgroundColor?: string; gradient?: string[]; accent?: string };
            return (
              <Look key={p.id} name={p.name} swatch={[data.backgroundColor ?? "#0b1013", data.gradient?.[0] ?? "#12343b", data.accent ?? "#74d8c4"]} onClick={() => patchAppearance(p.data)}>
                <IconButton size={28} label={t("Delete {name}", { name: p.name })} onClick={() => deletePreset(p.id)}><Trash2 className="size-3.5" /></IconButton>
              </Look>
            );
          })}
        </div>
      </section>

      <Group title={t("Welcome on Home")}><WelcomeRows /></Group>

      <Group title={t("Colors")}>
        <Row name={t("Theme")}>
          <Segmented label={t("Theme")} value={a.theme} onChange={(theme) => patchAppearance({ theme })} choices={[{ id: "dark", name: t("Dark") }, { id: "light", name: t("Light") }, { id: "system", name: t("Like Windows") }]} />
        </Row>
        <Row name={t("Accent color")} text={a.accentSource === "artwork" ? t("Follows the cover of the song that is playing.") : a.accentSource === "rainbow" ? t("Highlights show every color and slowly change.") : undefined}>
          <Segmented label={t("Accent color")} value={a.accentSource} onChange={(accentSource) => patchAppearance({ accentSource })} choices={[{ id: "artwork", name: t("From the cover") }, { id: "custom", name: t("My color") }, { id: "rainbow", name: t("Rainbow") }]} />
        </Row>
        {a.accentSource !== "rainbow" && <Row name={a.accentSource === "artwork" ? t("Color without a cover") : t("My color")}>
          {ACCENTS.map((c) => (
            <button key={c} type="button" aria-label={c} aria-pressed={a.accent === c} onClick={() => patchAppearance({ accent: c })} className="grid size-7 place-items-center rounded-full border border-line text-[#0b1013]" style={{ background: c }}>
              {a.accent === c && <Check className="size-4" strokeWidth={3} />}
            </button>
          ))}
          <ColorField label={t("Any color")} value={a.accent} onChange={(accent) => patchAppearance({ accent })} />
        </Row>}
      </Group>

      <Group title={t("Background")}>
        {!islands && <Row stacked name={t("Shows")} text={a.background === "reactive" ? t("Moves with the music and rests when it stops.") : a.background === "scene" ? t("Drifts by itself and leans into the music.") : undefined}>
          <BackgroundPicker />
        </Row>}
        {(a.background === "plain" || a.background === "gradient") && (
          <Row name={t("Base color")}><ColorField label={t("Base color")} value={a.backgroundColor} onChange={(backgroundColor) => patchAppearance({ backgroundColor })} /></Row>
        )}
        {a.background === "gradient" && (
          <Row name={t("Gradient colors")}>
            <ColorField label={t("First color")} value={a.gradient[0]} onChange={(c) => patchAppearance({ gradient: [c, a.gradient[1]] })} />
            <ColorField label={t("Second color")} value={a.gradient[1]} onChange={(c) => patchAppearance({ gradient: [a.gradient[0], c] })} />
          </Row>
        )}
        <Toggle name={t("See-through panels")} on={a.transparency} onChange={(transparency) => patchAppearance({ transparency })} />
        {a.transparency && (
          <Row name={t("Panel strength")}>
            <Range label={t("Panel strength")} min={10} max={95} value={a.panelOpacity} className="w-44!" onChange={(panelOpacity) => patchAppearance({ panelOpacity })} />
            <span className="w-11 text-right text-dim tabular-nums">{a.panelOpacity}%</span>
          </Row>
        )}
        {!isMobile() && !islands && <Row name={t("Window glass")} text={t("Lets the desktop shine through the whole window. Needs Windows 11, and a little more graphics power.")}>
          <Segmented label={t("Window glass")} value={a.windowMaterial} onChange={(windowMaterial) => patchAppearance({ windowMaterial })} choices={[{ id: "none", name: t("Off") }, { id: "mica", name: "Mica" }, { id: "acrylic", name: t("Acrylic") }]} />
        </Row>}
      </Group>

      <Group title={t("Layout")}>
        <Row name={t("Row height")}>
          <Segmented label={t("Row height")} value={a.density} onChange={(density) => patchAppearance({ density })} choices={[{ id: "compact", name: t("Compact") }, { id: "cozy", name: t("Medium") }, { id: "spacious", name: t("Roomy") }]} />
        </Row>
        <Row name={t("Corners")}>
          <Segmented label={t("Corners")} value={a.corners} onChange={(corners) => patchAppearance({ corners })} choices={[{ id: "sharp", name: t("Sharp") }, { id: "soft", name: t("Soft") }, { id: "round", name: t("Round") }]} />
        </Row>
        <Row name={t("Player bar")}>
          <Segmented label={t("Size")} value={a.layout} onChange={(layout) => patchAppearance({ layout })} choices={[{ id: "expanded", name: t("Expanded") }, { id: "compact", name: t("Compact") }]} />
          <Segmented label={t("Player bar")} value={a.playerBar} onChange={(playerBar) => patchAppearance({ playerBar })} choices={[{ id: "floating", name: t("Floating") }, { id: "docked", name: t("Docked") }]} />
        </Row>
        <Row name={t("Sidebar")}>
          <Segmented label={t("Sidebar")} value={a.sidebar} onChange={(sidebar) => patchAppearance({ sidebar })} choices={[{ id: "full", name: t("Full") }, { id: "icons", name: t("Icons only") }, { id: "hidden", name: t("Hidden") }]} />
        </Row>
        <Toggle name={t("Playlists in the sidebar")} on={a.sidebarPlaylists} onChange={(sidebarPlaylists) => patchAppearance({ sidebarPlaylists })} />
        <Row stacked name={t("Sidebar entries")} text={t("Reorder them with the arrows, and hide what you never use.")}>
          <OrderList<PageId> order={a.sidebarOrder} hidden={a.sidebarHidden} name={(id) => t(PAGE_INFO[id].name)} fixed="settings" onChange={(sidebarOrder, sidebarHidden) => patchAppearance({ sidebarOrder, sidebarHidden })} />
        </Row>
        <Row stacked name={t("Sections on Home")}>
          <OrderList<HomeSection> order={a.homeOrder} hidden={a.homeHidden} name={(id) => t(HOME_NAMES[id])} onChange={(homeOrder, homeHidden) => patchAppearance({ homeOrder, homeHidden })} />
        </Row>
      </Group>

      <Group title={t("Motion and effects")}>
        <Row name={t("Animation")}>
          <Segmented label={t("Animation")} value={a.motion} onChange={(motion) => patchAppearance({ motion })} choices={[{ id: "full", name: t("Full") }, { id: "subtle", name: t("Subtle") }, { id: "off", name: t("Off") }]} />
        </Row>
        {effect("artworkGlow", t("Glow behind the cover"))}
        {effect("pageTransitions", t("Pages slide in"))}
        {effect("hoverLift", t("Cards rise under the pointer"))}
        {effect("backgroundMotion", t("Background moves by itself"), t("Uses a little graphics power all the time."))}
        {effect("barVisualizer", t("Waves in the player bar"))}
        <Row name={t("Reaction to the music")}>
          <Range label={t("Reaction to the music")} min={20} max={200} step={5} value={a.sensitivity} className="w-44!" onChange={(sensitivity) => patchAppearance({ sensitivity })} />
          <span className="w-11 text-right text-dim tabular-nums">{a.sensitivity}%</span>
        </Row>
        <Row name={t("Visualizer frame rate")} text={t("Lower values save power.")}>
          <Select label={t("Visualizer frame rate")} value={String(a.visualizerFps)} onChange={(v) => patchAppearance({ visualizerFps: Number(v) })} choices={["24", "30", "60", "120"].map((id) => ({ id, name: `${id} fps` }))} />
        </Row>
      </Group>

      <Group title={t("Now playing")}>
        <Row name={t("Layout")}>
          <Segmented label={t("Layout")} value={a.nowPlaying.layout} onChange={(layout) => patchAppearance({ nowPlaying: { layout } })} choices={[{ id: "side", name: t("Side by side") }, { id: "center", name: t("Centered") }]} />
        </Row>
        <Row name={t("Cover")}>
          <Segmented label={t("Cover")} value={a.nowPlaying.cover} onChange={(cover) => patchAppearance({ nowPlaying: { cover } })} choices={[{ id: "square", name: t("Square") }, { id: "disc", name: t("Turning disc") }]} />
        </Row>
        <Row name={t("Background")}>
          <Segmented label={t("Background")} value={a.nowPlaying.background} onChange={(background) => patchAppearance({ nowPlaying: { background } })} choices={[{ id: "artwork", name: t("Cover art") }, { id: "reactive", name: t("Moves with the music") }, { id: "scene", name: t("Scene") }, { id: "plain", name: t("Plain") }]} />
        </Row>
        <Row name={t("Visualizer")}>
          <Select label={t("Visualizer")} value={a.nowPlaying.visualizer} onChange={(visualizer) => patchAppearance({ nowPlaying: { visualizer } })} choices={[{ id: "none", name: t("None") }, ...styles]} />
        </Row>
        <Toggle name={t("Show audio quality")} on={a.nowPlaying.quality} onChange={(quality) => patchAppearance({ nowPlaying: { quality } })} />
        <Toggle name={t("Show lyrics")} text={t("From the song's tags or an .lrc file beside it.")} on={a.nowPlaying.lyrics} onChange={(lyrics) => patchAppearance({ nowPlaying: { lyrics } })} />
      </Group>

      {!isMobile() && <Group title={t("Mini player")}>
        <Row name={t("Shape")}>
          <Segmented label={t("Shape")} value={a.mini.style} onChange={(style) => patchAppearance({ mini: { style } })} choices={[{ id: "bar", name: t("Bar") }, { id: "card", name: t("Card") }, { id: "disc", name: t("Disc") }, { id: "strip", name: t("Strip") }]} />
          <Button onClick={() => act(api.toggleMiniPlayer())}>{t("Show or hide")}</Button>
        </Row>
        <Row name={t("Visualizer")}>
          <Select label={t("Visualizer")} value={a.mini.visualizer} onChange={(visualizer) => patchAppearance({ mini: { visualizer } })} choices={[{ id: "none", name: t("None") }, ...styles]} />
        </Row>
        <Toggle name={t("Glass")} text={t("Blurs whatever is behind it.")} on={a.mini.glass} onChange={(glass) => patchAppearance({ mini: { glass } })} />
        <Row name={t("Glass strength")}>
          <Range label={t("Glass strength")} min={0} max={100} value={a.mini.tint} className="w-44!" onChange={(tint) => patchAppearance({ mini: { tint } })} />
          <span className="w-11 text-right text-dim tabular-nums">{a.mini.tint}%</span>
        </Row>
        <Toggle name={t("Always on top")} on={a.mini.onTop} onChange={(onTop) => patchAppearance({ mini: { onTop } })} />
      </Group>}
    </>
  );
}

/** One of the interfaces, drawn as a tiny window. */
function Material({ id, name, text }: { id: Interface; name: string; text: string }) {
  const pictures = useStills(["liquid"]);
  const glass = id === "glass";
  const part = glass
    ? "border border-white/25 bg-white/10 shadow-[inset_0_1px_0_rgb(255_255_255/.35)] backdrop-blur-[5px]"
    : "border border-white/8 bg-[#152025]";
  const on = useSettings((s) => s.appearance.interface === id);
  return (
    <button type="button" role="radio" aria-checked={on} onClick={() => chooseInterface(id)} className="group/tile min-w-0 text-left">
      <span className={cx("relative block h-36 overflow-hidden rounded-lg border-2 transition-colors", on ? "border-accent" : "border-line group-hover/tile:border-faint")}>
        {id === "islands" ? <Desktop /> : (
          <span className="absolute inset-0" style={glass ? { background: `#060708 ${pictures.liquid ? `url("${pictures.liquid}") center / cover` : ""}` } : { background: "radial-gradient(80% 90% at 15% 10%, #1b4a50, transparent), #0b1013" }}>
            <span className={cx("absolute top-3 bottom-12 left-3 w-[22%]", part, glass ? "rounded-[12px]" : "rounded-[7px]")} />
            <span className={cx("absolute top-3 right-3 bottom-12 left-[calc(22%+20px)]", part, glass ? "rounded-[12px]" : "rounded-[7px]")} />
            <span className={cx("absolute bottom-3 h-7", part, glass ? "inset-x-[14%] rounded-full" : "inset-x-3 rounded-[7px]")}>
              <span className={cx("absolute top-1/2 left-1/2 size-4 -translate-1/2 rounded-full", glass ? "bg-white" : "bg-[#74d8c4]")} />
            </span>
          </span>
        )}
        {on && <span className="absolute top-2 right-2 grid size-5 place-items-center rounded-full bg-accent text-ink"><Check className="size-3.5" strokeWidth={3} /></span>}
      </span>
      <span className="mt-2 block font-semibold">{name}</span>
      <span className="block text-[13px] text-dim text-pretty">{text}</span>
    </button>
  );
}

/** A desktop with panels scattered over it. */
function Desktop() {
  const part = "absolute rounded-[9px] border border-white/25 bg-[#101216]/85 shadow-[0_8px_16px_-6px_rgb(0_0_0/.7)]";
  return (
    <span className="absolute inset-0" style={{ background: "radial-gradient(70% 90% at 80% 10%, #5e7fa8, transparent), radial-gradient(70% 80% at 10% 90%, #7a5a86, transparent), #26364d" }}>
      <span className={cx(part, "top-6 bottom-14 left-[7%] w-[17%]")} />
      <span className={cx(part, "top-3.5 bottom-12 left-[29%] w-[42%]")} />
      <span className={cx(part, "top-9 right-[6%] bottom-13 w-[18%]")} />
      <span className={cx(part, "bottom-3.5 left-1/4 h-6 w-1/2 rounded-full")}><span className="absolute top-1/2 left-1/2 size-3.5 -translate-1/2 rounded-full bg-white" /></span>
    </span>
  );
}

const HOME_NAMES: Record<HomeSection, string> = {
  quick: "Quick start", today: "Album of the day", continue: "Pick up where you left off", recommended: "Recommended",
  added: "New in your library", rediscover: "Rediscover", artists: "Your artists", mostPlayed: "Most played", genres: "Genres",
  playlists: "Your playlists", favorites: "Favorites", stats: "Your last 30 days",
};

function Look({ name, swatch, onClick, children }: { name: string; swatch: string[]; onClick: () => void; children?: ReactNode }) {
  return (
    <div className="glass lift overflow-hidden rounded-lg!">
      <button type="button" onClick={onClick} aria-label={t("Use the look {name}", { name })} className="block h-16 w-full" style={{ background: `radial-gradient(90% 120% at 85% 100%, ${swatch[1]}, transparent), ${swatch[0]}` }}>
        <span className="ml-3 block h-1.5 w-12 rounded-full" style={{ background: swatch[2] }} />
      </button>
      <div className="flex h-10 items-center justify-between pr-1.5 pl-3">
        <button type="button" onClick={onClick} tabIndex={-1} className="min-w-0 flex-1 truncate text-left font-semibold">{name}</button>
        {children}
      </div>
    </div>
  );
}

function ColorField({ value, onChange, label }: { value: string; onChange: (c: string) => void; label: string }) {
  return (
    <label title={label} className="flex h-9 items-center gap-2 rounded-md border border-line bg-raised pr-3 pl-1.5">
      <input type="color" aria-label={label} value={value} onChange={(e) => onChange(e.target.value)} className="size-6 appearance-none overflow-hidden rounded-sm border-0 bg-transparent p-0 [&::-webkit-color-swatch]:border-0 [&::-webkit-color-swatch-wrapper]:p-0" />
      <span className="text-[13px] text-dim tabular-nums">{value}</span>
    </label>
  );
}

function OrderList<T extends string>({ order, hidden, name, fixed, onChange }: { order: T[]; hidden: T[]; name: (id: T) => string; fixed?: T; onChange: (order: T[], hidden: T[]) => void }) {
  const move = (i: number, by: number) => {
    const next = [...order];
    [next[i], next[i + by]] = [next[i + by]!, next[i]!];
    onChange(next, hidden);
  };
  return (
    <ul className="max-w-sm">
      {order.map((id, i) => {
        const off = hidden.includes(id);
        return (
          <li key={id} className="flex h-9 items-center">
            <span className={cx("flex-1", off && "text-faint line-through")}>{name(id)}</span>
            <IconButton size={30} label={t("Move {name} up", { name: name(id) })} disabled={i === 0} onClick={() => move(i, -1)}><ArrowUp className="size-4" /></IconButton>
            <IconButton size={30} label={t("Move {name} down", { name: name(id) })} disabled={i === order.length - 1} onClick={() => move(i, 1)}><ArrowDown className="size-4" /></IconButton>
            <IconButton size={30} label={off ? t("Show {name}", { name: name(id) }) : t("Hide {name}", { name: name(id) })} disabled={id === fixed} onClick={() => onChange(order, off ? hidden.filter((x) => x !== id) : [...hidden, id])}>
              {off ? <EyeOff className="size-4" /> : <Eye className="size-4" />}
            </IconButton>
          </li>
        );
      })}
    </ul>
  );
}
