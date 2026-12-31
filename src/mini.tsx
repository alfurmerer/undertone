import { MiniPlayer } from "./pages/MiniPlayer";
import { start } from "./start";

// The page shows its own window once it knows which shape it has.
void start(<MiniPlayer />, async () => undefined);
