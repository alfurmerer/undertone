import { createContext, type RefObject, useContext, useLayoutEffect, useState } from "react";

/** The element the current page scrolls in. */
export const ScrollContext = createContext<RefObject<HTMLElement | null>>({ current: null });

export const useScroller = () => useContext(ScrollContext);

/** How far `ref` starts below the top of the scrolling page. */
export function useOffsetTop(ref: RefObject<HTMLElement | null>): number {
  const scroller = useScroller();
  const [top, setTop] = useState(0);
  useLayoutEffect(() => {
    const [element, parent] = [ref.current, scroller.current];
    if (!element || !parent) return;
    const measure = () =>
      setTop(Math.round(element.getBoundingClientRect().top - parent.getBoundingClientRect().top + parent.scrollTop));
    measure();
    // Headers above can change height, for example when text wraps.
    const watcher = new ResizeObserver(measure);
    for (const child of parent.children) watcher.observe(child);
    return () => watcher.disconnect();
  }, [ref, scroller]);
  return top;
}
