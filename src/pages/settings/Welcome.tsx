import { RefreshCw } from "lucide-react";
import { useState } from "react";
import { Button, Segmented, Select } from "@/components/base";
import { GreetingText } from "@/components/Greeting";
import { t } from "@/i18n";
import { FONTS, greeting } from "@/services/welcome";
import { patchAppearance, useSettings } from "@/stores/settings";
import type { Welcome } from "@/themes/appearance";
import { Row, Toggle } from "./parts";

/** Rows that change how Home greets. Used in Settings and in its own dialog. */
export function WelcomeRows() {
  const w = useSettings((s) => s.appearance.welcome);
  const [, redraw] = useState(0);
  // Typed text is kept as typed, with its empty lines, until the field is left.
  const [lines, setLines] = useState<string | null>(null);
  const patch = (welcome: Partial<Welcome>) => patchAppearance({ welcome });
  return (
    <>
      <div className="flex min-h-28 items-center justify-between gap-4 px-5 py-5">
        <GreetingText welcome={w} className="min-w-0" />
        {w.varied && (
          <Button icon={<RefreshCw className="size-4" />} onClick={() => { greeting(w, new Date(), true); redraw((n) => n + 1); }}>{t("Another one")}</Button>
        )}
      </div>
      <Row name={t("Your name")} text={t("Stays on this device.")}>
        <input aria-label={t("Your name")} className="field w-52" maxLength={40} spellCheck={false} autoComplete="off" value={w.name} placeholder={t("No name")} onChange={(e) => patch({ name: e.target.value })} />
      </Row>
      <Row name={t("Font")}>
        <Select label={t("Font")} value={w.font} onChange={(font) => patch({ font })} choices={FONTS.map((f) => ({ id: f.id, name: f.id === "app" || f.id === "own" ? t(f.name) : f.name }))} />
        {w.font === "own" && <input aria-label={t("Name of the font")} className="field w-52" maxLength={80} spellCheck={false} value={w.ownFont} placeholder="Georgia" onChange={(e) => patch({ ownFont: e.target.value })} />}
      </Row>
      <Row name={t("Size")}>
        <Segmented label={t("Size")} value={w.size} onChange={(size) => patch({ size })} choices={[{ id: "small", name: t("Small") }, { id: "medium", name: t("Medium") }, { id: "large", name: t("Large") }]} />
      </Row>
      <Toggle name={t("Same font for every heading on Home")} on={w.everywhere} onChange={(everywhere) => patch({ everywhere })} />
      <Toggle name={t("Show the date")} on={w.date} onChange={(date) => patch({ date })} />
      <Toggle name={t("A new greeting every time")} text={t("Picked for the time of day and the day of the week.")} on={w.varied} onChange={(varied) => patch({ varied })} />
      {w.varied && (
        <>
          <Toggle name={t("Surprises")} text={t("Now and then something you did not expect.")} on={w.surprises} onChange={(surprises) => patch({ surprises })} />
          <Row stacked name={t("Your own greetings")} text={t("One per line. Write {name} where your name should go.")}>
            <textarea
              aria-label={t("Your own greetings")}
              rows={3}
              className="field w-full"
              value={lines ?? w.own.join("\n")}
              onChange={(e) => {
                setLines(e.target.value);
                patch({ own: e.target.value.split("\n").map((x) => x.trim().slice(0, 120)).filter(Boolean).slice(0, 50) });
              }}
              onBlur={() => setLines(null)}
            />
          </Row>
        </>
      )}
    </>
  );
}
