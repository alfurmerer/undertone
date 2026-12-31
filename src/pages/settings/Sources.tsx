import { ExternalLink } from "lucide-react";
import { useState } from "react";
import { Badge, Button, Switch } from "@/components/base";
import { t } from "@/i18n";
import { api, errorText } from "@/services/api";
import type { Source } from "@/services/types";
import { reloadSources, useLibrary } from "@/stores/library";
import { go } from "@/stores/nav";
import { act } from "@/stores/player";
import { useSettings } from "@/stores/settings";
import { toast } from "@/stores/ui";

export function SourceSettings() {
  const sources = useLibrary((s) => s.sources);
  const localOnly = useSettings((s) => s.settings.privacy.localOnly);
  return (
    <>
      <p className="mb-5 max-w-prose text-dim text-pretty">
        {t("Every source works on its own. Turning one off, or a service changing its rules, never affects your files or the other sources.")}
      </p>
      {localOnly && (
        <p className="glass mb-5 flex flex-wrap items-center gap-3 rounded-lg! px-5 py-3">
          {t("Local-only mode is on, so online sources are not contacted.")}
          <Button onClick={() => go({ page: "settings", tab: "privacy" })}>{t("Privacy settings")}</Button>
        </p>
      )}
      <ul className="space-y-3">{sources.map((s) => <SourceCard key={s.id} source={s} />)}</ul>
    </>
  );
}

function SourceCard({ source }: { source: Source }) {
  const { capabilities: can, credentials } = source;
  const usable = source.enabled && source.configured;
  const change = (call: Promise<void>) => act(call.then(reloadSources));
  return (
    <li className="glass rounded-lg! px-5 py-4">
      <div className="flex items-start gap-4">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="mr-1 text-[16px] font-semibold">{source.name}</h3>
            <Badge strong={can.playback === "full"}>{{ full: t("Full songs"), preview: t("Previews only"), embedded: t("Plays in its own player"), external: t("Opens in browser") }[can.playback]}</Badge>
            {can.downloads && <Badge>{t("Downloads where allowed")}</Badge>}
            {credentials.length > 0 && !source.configured && <Badge>{can.playback === "embedded" ? t("Searching needs your own key") : t("Needs your own key")}</Badge>}
          </div>
          <p className="mt-1.5 max-w-prose text-dim">{t(source.description)}</p>
          {source.terms.length > 0 && (
            <p className="mt-1.5 max-w-prose text-[13px] text-dim">
              {t("By turning it on you agree to:")}{" "}
              {source.terms.map(([name, url], i) => (
                <span key={url}>
                  {i > 0 && " · "}
                  <button type="button" className="underline underline-offset-2 hover:text-text" onClick={() => act(api.openPage(url))}>{t(name)}</button>
                </span>
              ))}
            </p>
          )}
        </div>
        <Switch label={source.name} on={source.enabled} onChange={(on) => change(api.enableSource(source.id, on))} disabled={source.id === "local"} />
      </div>
      {source.enabled && credentials.length > 0 && (
        <div className="mt-4 space-y-3 border-t border-line pt-4">
          {credentials.map((c) => <KeyField key={c.key} label={t(c.label)} saved={source.configured} onSave={(value) => api.setCredential(source.id, c.key, value)} />)}
          {source.setupUrl && (
            <Button look="ghost" className="-ml-3" icon={<ExternalLink className="size-4" />} onClick={() => act(api.openPage(source.setupUrl!))}>{usable ? t("Manage your key") : t("Get a key")}</Button>
          )}
          <p className="text-[13px] text-dim">{t("Keys are kept in Windows Credential Manager, not in the app's files.")}</p>
        </div>
      )}
    </li>
  );
}

function KeyField({ label, saved, onSave }: { label: string; saved: boolean; onSave: (value: string) => Promise<void> }) {
  const [value, setValue] = useState("");
  const save = async (text: string) => {
    try {
      await onSave(text);
      await reloadSources();
      setValue("");
      toast(text ? t("Key saved.") : t("Key removed."));
    } catch (e) {
      toast(errorText(e), "error");
    }
  };
  return (
    <form
      className="flex flex-wrap items-center gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        void save(value.trim());
      }}
    >
      <label className="flex min-w-60 flex-1 items-center gap-3">
        <span className="w-28 shrink-0 text-dim">{label}</span>
        <input type="password" autoComplete="off" className="field min-w-0 flex-1" value={value} placeholder={saved ? t("Saved") : ""} onChange={(e) => setValue(e.target.value)} />
      </label>
      <Button type="submit" disabled={!value.trim()}>{t("Save")}</Button>
      {saved && <Button look="ghost" onClick={() => void save("")}>{t("Remove")}</Button>}
    </form>
  );
}
