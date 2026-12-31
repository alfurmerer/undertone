import type { ComponentType } from "react";
import { PageTitle, Tabs } from "@/components/page";
import { t } from "@/i18n";
import { setTab } from "@/stores/nav";
import { AppearanceSettings } from "./settings/Appearance";
import { AudioSettings } from "./settings/Audio";
import { AboutSettings, DownloadSettings, GeneralSettings, PrivacySettings } from "./settings/Other";
import { SourceSettings } from "./settings/Sources";

const TABS = {
  appearance: { name: "Appearance", page: AppearanceSettings },
  audio: { name: "Audio", page: AudioSettings },
  sources: { name: "Sources", page: SourceSettings },
  downloads: { name: "Downloads", page: DownloadSettings },
  general: { name: "General", page: GeneralSettings },
  privacy: { name: "Privacy", page: PrivacySettings },
  about: { name: "About", page: AboutSettings },
} satisfies Record<string, { name: string; page: ComponentType }>;
type Tab = keyof typeof TABS;

export default function Settings({ tab }: { tab: string }) {
  const id: Tab = tab in TABS ? (tab as Tab) : "appearance";
  const Page = TABS[id].page;
  return (
    <div className="mx-auto max-w-4xl">
      <PageTitle>{t("Settings")}</PageTitle>
      <Tabs<Tab> value={id} onChange={setTab} tabs={(Object.keys(TABS) as Tab[]).map((id) => ({ id, name: t(TABS[id].name) }))} />
      <Page />
    </div>
  );
}
