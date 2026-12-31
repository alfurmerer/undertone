import { useEffect } from "react";

/** Tells the pane under the pointer where the pointer is, for its light. */
export function useShine(on: boolean): void {
  useEffect(() => {
    if (!on || !window.matchMedia("(hover: hover)").matches) return;
    let [handle, last]: [number, PointerEvent | null] = [0, null];
    const place = () => {
      handle = 0;
      for (let pane = (last!.target as Element).closest<HTMLElement>(".glass"); pane; pane = pane.parentElement?.closest<HTMLElement>(".glass") ?? null) {
        const box = pane.getBoundingClientRect();
        pane.style.setProperty("--mx", `${Math.round(last!.clientX - box.left)}px`);
        pane.style.setProperty("--my", `${Math.round(last!.clientY - box.top)}px`);
      }
    };
    const move = (e: PointerEvent) => {
      if (e.pointerType !== "mouse" || document.documentElement.dataset.motion === "off") return;
      last = e;
      if (!handle) handle = requestAnimationFrame(place);
    };
    window.addEventListener("pointermove", move, { passive: true });
    return () => {
      window.removeEventListener("pointermove", move);
      cancelAnimationFrame(handle);
    };
  }, [on]);
}
