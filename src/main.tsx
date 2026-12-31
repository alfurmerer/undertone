import { App } from "./App";
import { initPhone } from "./services/phone";
import { api } from "./services/api";
import { initLibrary } from "./stores/library";
import { start } from "./start";

initPhone();
void start(<App />, initLibrary).finally(() => {
  // One drawn frame first, so the window never opens empty.
  requestAnimationFrame(() => requestAnimationFrame(() => void api.windowReady()));
  // Frames do not run in a hidden window everywhere; do not depend on them.
  setTimeout(() => void api.windowReady(), 400);
});
