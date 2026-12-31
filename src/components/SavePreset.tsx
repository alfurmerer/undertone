import { Save } from "lucide-react";
import { useState } from "react";
import { t } from "@/i18n";
import type { Preset } from "@/services/types";
import { savePreset } from "@/stores/settings";
import { Button } from "./base";

/** A button that turns into a name field. */
export function SavePreset({ kind, data, label }: { kind: Preset["kind"]; data: object; label: string }) {
  const [name, setName] = useState<string | null>(null);
  if (name === null) return <Button icon={<Save className="size-4" />} onClick={() => setName("")}>{label}</Button>;
  return (
    <form
      className="flex gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        if (!name.trim()) return;
        savePreset(kind, name, data);
        setName(null);
      }}
      onKeyDown={(e) => e.key === "Escape" && setName(null)}
    >
      <input autoFocus className="field w-44" maxLength={60} placeholder={t("Name")} aria-label={t("Name")} value={name} onChange={(e) => setName(e.target.value)} />
      <Button type="submit" look="solid" disabled={!name.trim()}>{t("Save")}</Button>
    </form>
  );
}
