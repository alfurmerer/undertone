import { SlidersVertical, Trash2 } from "lucide-react";
import { useState } from "react";
import { Button, cx, IconButton, Range, Select, Switch } from "@/components/base";
import { SavePreset } from "@/components/SavePreset";
import { useAsync } from "@/hooks/useAsync";
import { t } from "@/i18n";
import { api } from "@/services/api";
import { applyCurve, CURVES, curveName, decibels, hertz } from "@/services/equalizer";
import { kilo } from "@/services/format";
import type { Equalizer as Eq } from "@/services/types";
import { usePlayer } from "@/stores/player";
import { deletePreset, isMobile, patchSettings, useSettings } from "@/stores/settings";
import { Group, Row } from "./parts";

export function AudioSettings() {
  const audio = useSettings((s) => s.settings.audio);
  const outputRate = usePlayer((s) => s.outputRate);
  const outputDevice = usePlayer((s) => s.outputDevice);
  const devices = useAsync(() => api.outputDevices(), [outputDevice]);
  const missing = audio.outputDevice && devices.data && !devices.data.some((d) => d.id === audio.outputDevice);
  return (
    <>
      <Group title={t("Output")}>
        {!isMobile() && <Row
          name={t("Device")}
          text={missing ? t("The chosen device is not connected, so the system's own choice is used.") : outputRate ? t("Playing at {rate} kHz.", { rate: kilo(outputRate) }) : undefined}
        >
          <Select
            label={t("Device")}
            value={audio.outputDevice}
            onChange={(outputDevice) => patchSettings({ audio: { outputDevice } }, 0)}
            choices={[
              { id: "", name: t("System default") },
              ...(devices.data ?? []).map((d) => ({ id: d.id, name: d.name })),
              ...(missing ? [{ id: audio.outputDevice, name: t("Disconnected device") }] : []),
            ]}
          />
        </Row>}
        <Row name={t("Crossfade")} text={t("Blends the end of a song into the next. At zero, albums play without gaps.")}>
          <Range label={t("Crossfade")} min={0} max={12} step={0.5} value={audio.crossfadeSecs} className="w-44!" onChange={(crossfadeSecs) => patchSettings({ audio: { crossfadeSecs } })} />
          <span className="w-12 text-right text-dim tabular-nums">{audio.crossfadeSecs ? `${audio.crossfadeSecs} s` : t("Off")}</span>
        </Row>
        <Row name={t("Even out loudness")} text={t("Uses the ReplayGain values stored in your files.")}>
          <Select
            label={t("Even out loudness")}
            value={audio.replayGain}
            onChange={(replayGain) => patchSettings({ audio: { replayGain } }, 0)}
            choices={[{ id: "off", name: t("Off") }, { id: "track", name: t("Per song") }, { id: "album", name: t("Per album") }]}
          />
        </Row>
        {audio.replayGain !== "off" && (
          <Row name={t("Extra gain with ReplayGain")}>
            <Range label={t("Extra gain with ReplayGain")} min={-12} max={12} step={0.5} value={audio.replayGainPreampDb} className="w-44!" onChange={(replayGainPreampDb) => patchSettings({ audio: { replayGainPreampDb } })} />
            <span className="w-14 text-right text-dim tabular-nums">{decibels(audio.replayGainPreampDb)} dB</span>
          </Row>
        )}
      </Group>
      <EqualizerCard eq={audio.equalizer} />
    </>
  );
}

function EqualizerCard({ eq }: { eq: Eq }) {
  const presets = useSettings((s) => s.presets).filter((p) => p.kind === "equalizer");
  const [advanced, setAdvanced] = useState(false);
  const set = (equalizer: Partial<Eq>) => patchSettings({ audio: { equalizer } });
  const setBand = (i: number, patch: Partial<Eq["bands"][number]>) => set({ enabled: true, bands: eq.bands.map((b, j) => (i === j ? { ...b, ...patch } : b)) });
  const chosen = curveName(eq);
  return (
    <section className="mb-8">
      <div className="flex items-center justify-between">
        <h2 className="text-lg font-bold">{t("Equalizer")}</h2>
        <Switch label={t("Equalizer")} on={eq.enabled} onChange={(enabled) => set({ enabled })} />
      </div>
      <div className={cx("glass mt-3 rounded-lg! p-5 transition-opacity", !eq.enabled && "opacity-60")}>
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
    </section>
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
    <svg viewBox="0 0 1000 100" preserveAspectRatio="none" aria-hidden className="my-4 h-20 w-full">
      <line x1="0" x2="1000" y1="50" y2="50" stroke="var(--line)" vectorEffect="non-scaling-stroke" />
      <polygon points={`0,50 ${points.join(" ")} 1000,50`} fill="var(--accent)" opacity="0.16" />
      <polyline points={points.join(" ")} fill="none" stroke="var(--accent)" strokeWidth="2" vectorEffect="non-scaling-stroke" />
    </svg>
  );
}
