import type { ContentErrorKind } from "../ipc/content";

export const STOP_GAME_TO_DELETE = "Stop the game to delete";

export const moreActions = (name: string) => `More actions for ${name}`;

export function deleteItemFailure(kind: ContentErrorKind, name: string): string {
  return kind === "playing" ? STOP_GAME_TO_DELETE : `Couldn't delete ${name}`;
}
