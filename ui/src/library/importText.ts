import type { ContentErrorKind } from "../ipc/content";

export const IMPORT = "Import";
export const DROP_TO_IMPORT = "Drop to import";
export const STOP_GAME_TO_IMPORT = "Stop the game to import";

const lines: Partial<Record<ContentErrorKind, string>> = {
  not_content: "That file isn't a world or pack",
  unsupported_content: "Only worlds, add-ons and resource packs can be imported",
  too_large: "That file is too large",
  no_space: "Not enough disk space",
  playing: STOP_GAME_TO_IMPORT,
};

export function importFailure(kind: ContentErrorKind): string {
  return lines[kind] ?? "Couldn't import that file";
}
