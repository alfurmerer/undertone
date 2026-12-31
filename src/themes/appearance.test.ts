import { describe, expect, it } from "vitest";
import { BUILT_IN, DEFAULTS, PAGES, reconcile, resolveAppearance } from "./appearance";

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
