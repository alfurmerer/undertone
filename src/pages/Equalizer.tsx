import { Switch } from "@/components/base";
import { Equalizer } from "@/components/Equalizer";
import { PageTitle } from "@/components/page";
import { t } from "@/i18n";
import { usePlayer } from "@/stores/player";
import { patchSettings, useSettings } from "@/stores/settings";

export default function EqualizerPage() {
  const on = useSettings((s) => s.settings.audio.equalizer.enabled);
  const embedded = usePlayer((s) => s.embed !== null);
  return (
    <div className="mx-auto max-w-4xl">
      <PageTitle actions={<Switch label={t("Equalizer")} on={on} onChange={(enabled) => patchSettings({ audio: { equalizer: { enabled } } })} />}>{t("Equalizer")}</PageTitle>
      <p className="-mt-2 mb-5 max-w-prose text-dim text-pretty">
        {embedded ? t("This song plays in YouTube's own player, which the equalizer cannot reach. It applies again to the next song from elsewhere.") : t("Pick a starting point, then shape it by hand. Double-click a band to set it back to zero.")}
      </p>
      <Equalizer />
    </div>
  );
}
