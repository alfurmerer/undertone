import { useMedia } from "./useMedia";

/** Narrower or lower than any desktop window can get. */
export const usePhone = () => useMedia("(max-width: 699px), (max-height: 479px)");
/** Held upright: everything goes in one column. */
export const useUpright = () => useMedia("(max-width: 699px)");

const touch = window.matchMedia("(hover: none)");
/** Operated with fingers, where a tap does what a double click does. */
export const isTouch = () => touch.matches;
