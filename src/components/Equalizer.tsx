import { SlidersVertical, Trash2 } from "lucide-react";
import { useState } from "react";
import { t } from "@/i18n";
import { applyCurve, CURVES, curveName, decibels, hertz } from "@/services/equalizer";
import type { Equalizer as Eq } from "@/services/types";
import { deletePreset, patchSettings, useSettings } from "@/stores/settings";
import { Visualizer } from "@/visualizers/Visualizer";
import { Button, cx, IconButton, Range } from "./base";
import { SavePreset } from "./SavePreset";

/** Ten bands with a drawing of what they do. Used on its own page and in Settings. */
export function Equalizer() {
  const eq = useSettings((s) => s.settings.audio.equalizer);
  const presets = useSettings((s) => s.presets).filter((p) => p.kind === "equalizer");
  const [advanced, setAdvanced] = useState(false);
  const set = (equalizer: Partial<Eq>) => patchSettings({ audio: { equalizer } });
  const setBand = (i: number, patch: Partial<Eq["bands"][number]>) => set({ enabled: true, bands: eq.bands.map((b, j) => (i === j ? { ...b, ...patch } : b)) });
  const chosen = curveName(eq);
  return (
      <div className={cx("glass rounded-lg! p-5 transition-opacity", !eq.enabled && "opacity-60")}>
        <div className="flex flex-wrap gap-1.5">
          {CURVES.map((c) => (
            <button
              key={c.name}
              type="button"
              aria-pressed={eq.enabled && chosen === c.name}
              onClick={() => set(applyCurve(eq, c.gains))}
              className={cx("h-8 rounded-full px-3.5 font-medium", eq.enabled && chosen === c.name ? "bg-accent text-ink" : "bg-raised hover:bg-hover")}
            >
              {t(c.name)}
            </button>
          ))}
          {presets.map((p) => (
            <span key={p.id} className="flex h-8 items-center rounded-full border border-line pl-3.5 font-medium">
              <button type="button" className="h-full" onClick={() => set({ ...(p.data as unknown as Eq), enabled: true })}>{p.name}</button>
              <IconButton size={28} label={t("Delete {name}", { name: p.name })} onClick={() => deletePreset(p.id)}><Trash2 className="size-3.5" /></IconButton>
            </span>
          ))}
        </div>
        <Curve eq={eq} />
        <div className="grid grid-cols-10 gap-1">
          {eq.bands.map((band, i) => (
            <div key={i} className="flex flex-col items-center">
              <span className="mb-1 text-[12px] font-semibold tabular-nums">{decibels(band.gainDb)}</span>
              <div className="h-40" onDoubleClick={() => setBand(i, { gainDb: 0 })}>
                <Range vertical label={`${hertz(band.freq)} Hz`} text={`${decibels(band.gainDb)} dB`} min={-12} max={12} step={0.5} value={band.gainDb} onChange={(gainDb) => setBand(i, { gainDb })} />
              </div>
              {advanced ? (
                <>
                  <NumberField label={t("Frequency of band {n}", { n: i + 1 })} value={band.freq} min={20} max={20000} onChange={(freq) => setBand(i, { freq })} />
                  <NumberField label={t("Width of band {n}", { n: i + 1 })} value={band.q} min={0.2} max={10} onChange={(q) => setBand(i, { q })} />
                </>
              ) : (
                <span className="mt-1 text-[12px] text-dim">{hertz(band.freq)}</span>
              )}
            </div>
          ))}
        </div>
        {advanced && <p className="mt-2 text-[13px] text-dim">{t("Upper boxes: center frequency in Hz. Lower boxes: Q, where a higher value makes the band narrower.")}</p>}
        <div className="mt-5 grid gap-x-8 gap-y-1 sm:grid-cols-3">
          {([["bassDb", "Bass"], ["trebleDb", "Treble"], ["preampDb", "Overall level"]] as const).map(([key, name]) => (
            <label key={key} className="block">
              <span className="flex justify-between text-[13px]"><span className="text-dim">{t(name)}</span><span className="tabular-nums">{decibels(eq[key])} dB</span></span>
              <Range label={t(name)} min={-12} max={12} step={0.5} value={eq[key]} onChange={(v) => set({ enabled: true, [key]: v })} />
            </label>
          ))}
        </div>
        <div className="mt-4 flex flex-wrap items-center gap-2">
          <Button look={advanced ? "soft" : "ghost"} aria-pressed={advanced} icon={<SlidersVertical className="size-4" />} onClick={() => setAdvanced(!advanced)}>{t("Adjust frequencies")}</Button>
          <span className="ml-auto"><SavePreset kind="equalizer" data={eq} label={t("Save as profile")} /></span>
        </div>
      </div>
  );
}

function NumberField({ label, value, min, max, onChange }: { label: string; value: number; min: number; max: number; onChange: (v: number) => void }) {
  const [text, setText] = useState<string | null>(null);
  const commit = () => {
    const n = Number(text?.replace(",", "."));
    if (text !== null && Number.isFinite(n) && text.trim()) onChange(Math.min(max, Math.max(min, n)));
    setText(null);
  };
  return (
    <input
      aria-label={label}
      title={label}
      inputMode="decimal"
      value={text ?? String(Number(value.toFixed(2)))}
      onChange={(e) => setText(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
      className="field mt-1 h-7! w-full max-w-16 px-1! text-center text-[12px]!"
    />
  );
}

/** Response of a peaking filter, close enough to draw. */
function response(eq: Eq, f: number): number {
  let total = 0;
  for (const b of eq.bands) {
    const octaves = Math.log2(f / b.freq);
    total += b.gainDb / (1 + (octaves * b.q * 1.6) ** 2);
  }
  total += eq.bassDb / (1 + (f / 110) ** 2);
  total += eq.trebleDb / (1 + (8000 / f) ** 2);
  return total;
}

function Curve({ eq }: { eq: Eq }) {
  const points = Array.from({ length: 121 }, (_, i) => {
    const f = 20 * 1000 ** (i / 120);
    const y = 50 - Math.max(-16, Math.min(16, response(eq, f))) * 2.8;
    return `${(i / 120) * 1000},${y.toFixed(1)}`;
  });
  return (
    <div className="relative my-4 h-28 overflow-hidden rounded-md">
      {/* What is playing right now, behind the curve that shapes it. */}
      {eq.enabled && <Visualizer style="bars" className="absolute inset-0 size-full opacity-20" />}
      <svg viewBox="0 0 1000 100" preserveAspectRatio="none" aria-hidden className="relative size-full">
      <line x1="0" x2="1000" y1="50" y2="50" stroke="var(--line)" vectorEffect="non-scaling-stroke" />
      <polygon points={`0,50 ${points.join(" ")} 1000,50`} fill="var(--accent)" opacity="0.16" />
      <polyline points={points.join(" ")} fill="none" stroke="var(--accent)" strokeWidth="2" vectorEffect="non-scaling-stroke" />
      </svg>
    </div>
  );
}
