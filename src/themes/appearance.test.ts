import { describe, expect, it } from "vitest";
import { adopt, BUILT_IN, DEFAULTS, PAGES, reconcile, resolveAppearance, switchTo } from "./appearance";

/** As the settings store and the backend do it. */
function merge(target: unknown, patch: unknown): any {
  const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
  if (!isObject(target) || !isObject(patch)) return patch;
  return Object.entries(patch).reduce<Record<string, unknown>>((out, [k, v]) => ({ ...out, [k]: isObject(v) ? merge(out[k] ?? {}, v) : v }), { ...target });
}

describe("appearance", () => {
  it("fills gaps and ignores values of the wrong type", () => {
    const a = resolveAppearance({ accent: "#ffffff", panelOpacity: "lots", effects: { hoverLift: false }, junk: 1 });
    expect(a.accent).toBe("#ffffff");
    expect(a.panelOpacity).toBe(DEFAULTS.panelOpacity);
    expect(a.effects).toEqual({ ...DEFAULTS.effects, hoverLift: false });
    expect("junk" in a).toBe(false);
  });

  it("keeps a saved order while new pages appear beside their neighbours", () => {
    expect(reconcile(["b", "x", "b"] as string[], ["a", "b", "c"])).toEqual(["a", "b", "c"]);
    expect(reconcile(["d", "b", "a"], ["a", "b", "c", "d"])).toEqual(["d", "b", "c", "a"]);
    expect(resolveAppearance({ sidebarOrder: ["library"] }).sidebarOrder).toHaveLength(PAGES.length);
  });

  it("keeps an older look for the classic interface", () => {
    const old = { accent: "#ff0000", accentSource: "custom", nowPlaying: { background: "plain", cover: "disc" } };
    let saved = merge(old, adopt(old)) as Record<string, unknown>;
    expect(resolveAppearance(saved)).toMatchObject({ interface: "glass", accent: DEFAULTS.accent, backgroundScene: "liquid", nowPlaying: { background: "scene", cover: "disc" } });
    expect(adopt(saved)).toEqual({});
    saved = merge(saved, switchTo("classic", saved));
    expect(resolveAppearance(saved)).toMatchObject({ interface: "classic", accent: "#ff0000", background: "artwork", nowPlaying: { background: "plain" } });
    // Changes made in one do not reach the other.
    saved = merge(saved, { accent: "#00ff00" });
    saved = merge(saved, switchTo("glass", saved));
    expect(resolveAppearance(saved).accent).toBe(DEFAULTS.accent);
    saved = merge(saved, switchTo("classic", saved));
    expect(resolveAppearance(saved).accent).toBe("#00ff00");
    expect(adopt({})).toEqual({ interface: "glass" });
  });

  it("never hides the settings page", () => {
    expect(resolveAppearance({ sidebarHidden: ["settings", "home"] }).sidebarHidden).toEqual(["home"]);
  });

  it("built-in looks only use known options", () => {
    for (const { look } of BUILT_IN) {
      for (const [key, value] of Object.entries(look)) {
        const resolved = resolveAppearance({ [key]: value })[key as keyof typeof DEFAULTS];
        const isGroup = typeof value === "object" && !Array.isArray(value);
        expect(resolved).toEqual(isGroup ? expect.objectContaining(value) : value);
      }
    }
  });
});
