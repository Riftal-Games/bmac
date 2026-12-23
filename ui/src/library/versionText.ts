import type { VersionDeleteErrorKind } from "../ipc/versions";
import { STOP_GAME_FIRST } from "./profileText";

export const GAME_VERSIONS = "Game versions";
export const DELETING = "Deleting";
export const WAIT_FOR_DOWNLOAD = "Wait for the download to finish";

export const deleteVersionLabel = (name: string) => `Delete ${name}`;
export const deletingVersionLabel = (name: string) => `Deleting ${name}`;

/**
 * The line for a delete that failed. `busy` is a download, another delete or another bmac, and the page can't tell
 * which. A version already gone counts as deleted, so has no line.
 */
export function deleteVersionFailure(kind: VersionDeleteErrorKind, name: string): string {
  switch (kind) {
    case "playing":
      return `${STOP_GAME_FIRST}.`;
    case "busy":
      return "Busy right now. Try again in a moment.";
    case "folder_unwritable":
      return `Couldn't delete ${name}. Restart your Mac and try again.`;
    case "disk":
      return `Couldn't delete ${name}.`;
    default:
      return `Couldn't delete ${name}. Try again.`;
  }
}
