import { playFailures } from "../google/playText";
import type { ApkImportError, VersionDeleteErrorKind, VersionImportErrorKind } from "../ipc/versions";
import type { GoogleAccountState } from "../google/useGoogleAccount";
import { TERMS_REQUIRED, type Block } from "../versions/downloadBlock";
import { fileLabel } from "../versions/downloadText";
import { STOP_GAME_FIRST } from "./profileText";

export const GAME_VERSIONS = "Game versions";
export const DELETING = "Deleting";
export const WAIT_FOR_DOWNLOAD = "Wait for the download to finish";
export const WAIT_FOR_IMPORT = "Wait for the import to finish";
export const IMPORTING = "Importing";
export const VERSION_FOLDER = "Version folder";
export const APK_FILES = "APK files";

export const deleteVersionLabel = (name: string) => `Delete ${name}`;
export const deletingVersionLabel = (name: string) => `Deleting ${name}`;
export const deletedVersion = (name: string) => `Deleted ${name}`;
/** How long a finished import or delete stays in the screen reader's live region, long enough to be spoken. */
export const SAID_MS = 5_000;

export const importedVersion = (name: string) => `Imported ${name}`;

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

/**
 * What keeps an import of APK files from starting, for Settings: what keeps a download from starting, with the reasons
 * that name a download naming an import.
 */
export function importBlock(block: Block | null, account: GoogleAccountState["status"]): Block | null {
  if (block === null) return null;
  if (account === "signed_out") return { ...block, text: "Sign in to import." };
  if (account === "signing_in") return { ...block, text: "Finish signing in to Google to import." };
  return block.text === TERMS_REQUIRED ? { ...block, text: "Accept Google Play's terms to import" } : block;
}

const apkImportTryAgain = "Couldn't import those files. Try again.";

const apkImportLines: Record<Exclude<ApkImportError["kind"], "missing_apk">, string | null> = {
  mixed_apks: "Pick one version's APK files, each only once.",
  bad_apk: "Those APK files can't be used. Get a fresh copy of them.",
  other_app: "Pick Minecraft's APK files.",
  not_genuine: "Pick Minecraft's original APK files from Google Play.",
  already_installed: "That version is already installed. Pick another version's files.",
  busy: importVersionFailures.busy,
  no_space: importVersionFailures.no_space,
  folder_unwritable: importVersionFailures.folder_unwritable,
  disk: "Couldn't read those files. Check that you can open them, then try again.",
  changed: "A file changed during the import. Try again.",
  too_large: "Those files are too large. Get a fresh copy of them.",
  own_folder: "Pick APK files outside bmac's own data.",
  not_signed_in: playFailures.not_signed_in,
  // The live state of Google Play's terms says what to do.
  terms_not_accepted: null,
  terms_changed: null,
  // Google gives one answer for an account without the game and for a version it doesn't offer.
  not_offered: "Use the account that owns the game, or pick another version.",
  network: playFailures.network,
  unusable: playFailures.unusable,
  refused: playFailures.refused,
  store: playFailures.store,
  not_a_version: apkImportTryAgain,
  uncopyable: apkImportTryAgain,
  internal: apkImportTryAgain,
  forbidden: apkImportTryAgain,
  unknown: apkImportTryAgain,
};

/** The line for an APK import that failed, saying what to do, or null for a terms failure. */
export function apkImportFailure(error: ApkImportError): string | null {
  if (error.kind !== "missing_apk") return apkImportLines[error.kind];
  const label = fileLabel(error.file);
  // The game's two APKs share a label, and a player finds a file by its name.
  const named = `${label}.apk` === error.file ? `the ${label} APK` : `the ${label} file (${error.file})`;
  return `Pick the files again, adding ${named}.`;
}
