import { Range, Select, Switch } from "@/components/base";
import { Equalizer } from "@/components/Equalizer";
import { useAsync } from "@/hooks/useAsync";
import { t } from "@/i18n";
import { api } from "@/services/api";
import { decibels } from "@/services/equalizer";
import { kilo } from "@/services/format";
import { usePlayer } from "@/stores/player";
import { isMobile, patchSettings, useSettings } from "@/stores/settings";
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
      <section className="mb-8">
        <div className="mb-3 flex items-center justify-between">
          <h2 className="text-lg font-bold">{t("Equalizer")}</h2>
          <Switch label={t("Equalizer")} on={audio.equalizer.enabled} onChange={(enabled) => patchSettings({ audio: { equalizer: { enabled } } })} />
        </div>
        <Equalizer />
      </section>
    </>
  );
}
