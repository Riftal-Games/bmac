import type { VersionDeleteErrorKind, VersionImportErrorKind } from "../ipc/versions";
import { STOP_GAME_FIRST } from "./profileText";

export const GAME_VERSIONS = "Game versions";
export const DELETING = "Deleting";
export const WAIT_FOR_DOWNLOAD = "Wait for the download to finish";
export const WAIT_FOR_IMPORT = "Wait for the import to finish";
export const IMPORTING = "Importing";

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

const importTryAgain = "Couldn't import that folder. Try again.";

/** The line for an import that failed, saying what to do. `busy` here is another bmac, or work the page can't see. */
export const importVersionFailures: Record<VersionImportErrorKind, string> = {
  not_a_version: "Choose a Minecraft version folder.",
  already_installed: "That version is already installed. Choose another folder.",
  busy: "Busy right now. Try again in a moment.",
  no_space: "Not enough disk space. Free some up and try again.",
  folder_unwritable: "Couldn't save the version. Restart your Mac and try again.",
  disk: "Couldn't read that folder. Check that you can open it, then try again.",
  changed: "The folder changed during the import. Try again.",
  uncopyable: "Couldn't copy that folder. Get a fresh copy of the version.",
  too_large: "That folder is too large. Remove extra files from it, then try again.",
  own_folder: "Choose a folder outside bmac's own data.",
  internal: importTryAgain,
  forbidden: importTryAgain,
  unknown: importTryAgain,
};
