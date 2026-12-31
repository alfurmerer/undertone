import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import italian, { SAME } from "./it";
import { backendTexts, textsIn } from "./strings";

const wanted = new Map<string, string>();
for (const file of readdirSync("src", { recursive: true, encoding: "utf8" })) {
  if (!/\.tsx?$/.test(file) || /\.test\.|i18n/.test(file)) continue;
  for (const text of textsIn(file, readFileSync(`src/${file}`, "utf8"))) if (text) wanted.set(text, file);
}
const providers = "src-tauri/src/providers";
for (const file of readdirSync(providers)) {
  for (const text of backendTexts(readFileSync(`${providers}/${file}`, "utf8"))) if (text) wanted.set(text, file);
}
for (const text of backendTexts(readFileSync("src-tauri/src/recommend.rs", "utf8"))) wanted.set(text, "recommend.rs");
// Colour pairs, identifiers, and the names of the built-in looks.
const NOT_TEXT = /^#|^[a-z]+$/;
const NAMES = ["Tidepool", "Ember", "Northern", "Deep Space", "Event Horizon", "Snowfall", "Neon Drive", "Prism", "Midnight", "Paper", "Liquid Chrome", "Black Silk", "Instrument Serif", "Fraunces", "Space Grotesk", "Unbounded", "Caveat", "JetBrains Mono", "English", "Italiano"];
const WORDS = ["contains", "is"];

const gaps = (text: string) => [...text.matchAll(/\{\w+\}/g)].map((m) => m[0]).sort();

describe("Italian", () => {
  it("covers every text in the app", () => {
    const missing = [...wanted].filter(
      ([text]) => !(text in italian) && !SAME.includes(text) && !NAMES.includes(text) && (!NOT_TEXT.test(text) || WORDS.includes(text)),
    );
    expect(missing).toEqual([]);
  });

  it("has no entries nothing uses", () => {
    expect([...Object.keys(italian), ...SAME].filter((text) => !wanted.has(text))).toEqual([]);
  });

  it("keeps the gaps that get filled in", () => {
    for (const [text, translation] of Object.entries(italian)) expect(gaps(translation), text).toEqual(gaps(text));
  });
});
