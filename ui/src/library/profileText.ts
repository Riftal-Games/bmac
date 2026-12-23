import type { GameErrorKind, GameOutcome, GameState } from "../ipc/game";
import type { ProfileErrorKind, WindowSize } from "../ipc/profiles";
import type { DownloadErrorKind } from "../ipc/versions";

export const NOT_DOWNLOADED = "Not downloaded";
export const NO_VERSION = "No version";
export const DOWNLOADING = "Downloading";
export const PLAYING = "Playing";

/** Whether `version` is missing from this Mac. An unknown installed list claims nothing. */
export function notDownloaded(version: string | null, installed: readonly string[] | null): boolean {
  return version !== null && installed !== null && !installed.includes(version);
}

/**
 * A profile's second line in the sidebar. `downloading` names the version being downloaded, if one is; `playing` is
 * whether this profile's game runs.
 */
export function versionLine(
  version: string | null,
  installed: readonly string[] | null,
  downloading: string | null = null,
  playing = false,
): string {
  if (playing) return version === null ? PLAYING : `${version} · ${PLAYING}`;
  if (version === null) return NO_VERSION;
  if (version === downloading) return `${version} · ${DOWNLOADING}`;
  return notDownloaded(version, installed) ? `${version} · ${NOT_DOWNLOADED}` : version;
}

export const CHOOSE_VERSION = "Choose a version";

/** T-033's rule: a name is trimmed and holds 1 to 40 characters. The backend refuses control characters itself. */
export const NAME_MAX_CHARS = 40;
export const ENTER_NAME = "Enter a name";
export const NAME_TOO_LONG = `Use ${NAME_MAX_CHARS} characters or fewer`;

/** Why a new profile's name can't be used, or null when it can. Characters count as the backend counts them. */
export function nameProblem(name: string): string | null {
  const trimmed = name.trim();
  if (trimmed === "") return ENTER_NAME;
  return [...trimmed].length > NAME_MAX_CHARS ? NAME_TOO_LONG : null;
}

/** The New profile sheet's one line when creating the profile fails. */
export function createFailure(kind: ProfileErrorKind): string {
  switch (kind) {
    case "bad_profile_name":
      return "Choose another name.";
    case "bad_name":
      return "Choose another version.";
    case "disk":
      return "Couldn't create the profile. Check your Mac's free space, then try again.";
    default:
      return "Couldn't create the profile. Try again.";
  }
}

export const PROFILE_OPTIONS = "Profile options";
export const RENAME = "Rename";
export const DUPLICATE = "Duplicate";
/**
 * Why Play is off in every profile while a duplicate runs, as the backend would start the game only after the copy,
 * and why Delete is off for the profile being copied, as the copy fails without it.
 */
export const WAIT_FOR_DUPLICATE = "Wait for the duplicate to finish";
export const DELETE = "Delete";
export const WINDOW_SIZE = "Window size";
export const DEFAULT_SIZE = "Default";
export const SAVE = "Save";

export function sizeLabel({ width, height }: WindowSize): string {
  return `${width} × ${height}`;
}

/** The Window size sheet's one line when saving fails. A profile already gone closes the sheet instead. */
export function windowFailure(kind: ProfileErrorKind): string {
  switch (kind) {
    case "bad_window_size":
      return "Choose another size.";
    case "disk":
      return "Couldn't save the size. Check your Mac's free space, then try again.";
    default:
      return "Couldn't save the size. Try again.";
  }
}

/** Why Delete is off in the options menu: the backend's `last_profile` rule, checked before the player meets it. */
export const KEEP_ONE_PROFILE = "Keep at least one profile";
/** Why Duplicate and Delete are off in every profile while a game is starting, running or stopping. */
export const STOP_GAME_FIRST = "Stop the game first";

/** The delete confirmation's whole question. */
export function deleteQuestion(name: string): string {
  return `Delete ${name}?`;
}

/** The Rename sheet's one line when renaming fails. A profile already gone closes the sheet instead. */
export function renameFailure(kind: ProfileErrorKind): string {
  switch (kind) {
    case "bad_profile_name":
      return "Choose another name.";
    case "disk":
      return "Couldn't rename the profile. Check your Mac's free space, then try again.";
    default:
      return "Couldn't rename the profile. Try again.";
  }
}

/**
 * The line under the profile delete's question. `worlds` is how many the profile has, or null when that isn't known;
 * no number is given for none.
 */
export function deleteProfileWarning(worlds: number | null): string {
  if (worlds === null || worlds === 0) return "Its worlds and packs are deleted too.";
  return `Its ${worlds} ${worlds === 1 ? "world" : "worlds"} and its packs are deleted too.`;
}

/** The profile header's one line when deleting fails and the profile is still there. */
export function deleteFailure(kind: ProfileErrorKind): string {
  switch (kind) {
    case "last_profile":
      return `${KEEP_ONE_PROFILE}.`;
    case "playing":
      return `${STOP_GAME_FIRST}.`;
    case "no_space":
      return "Not enough space to delete. Free some up and try again.";
    case "folder_unwritable":
      return "Couldn't delete the profile. Restart your Mac and try again.";
    default:
      return "Couldn't delete the profile. Try again.";
  }
}

/** The line when the profile `name` is deleted but some of its files are still on this Mac. */
export function deleteLeftover(name: string): string {
  return `Couldn't remove all of ${name}'s files.`;
}

const duplicateTryAgain = "Couldn't duplicate the profile. Try again.";

/** The profile header's one line when duplicating fails. A profile already gone is dropped instead. */
export function duplicateFailure(kind: ProfileErrorKind): string {
  switch (kind) {
    case "playing":
      return `${STOP_GAME_FIRST}.`;
    case "no_space":
      return "Not enough space to duplicate. Free some up and try again.";
    case "folder_unwritable":
      return "Couldn't duplicate the profile. Restart your Mac and try again.";
    case "uncopyable":
      return "This profile has a link or special file. Remove it, then try again.";
    default:
      return duplicateTryAgain;
  }
}

export const VERSIONS_FAILED = "Couldn't load versions";

/** The one line shown when saving a profile's version fails, saying what to do. */
export function versionFailure(kind: ProfileErrorKind): string {
  switch (kind) {
    case "disk":
      return "Couldn't save the version. Check your Mac's free space, then try again.";
    case "unknown_profile":
      return "This profile no longer exists. Choose another profile.";
    default:
      return "Couldn't save the version. Try again.";
  }
}

const tryAgain = "Download failed. Try again.";

/**
 * The profile header's line for a failed download: one sentence saying what the player can do. The Download button is
 * the retry, so no line asks for one.
 */
export const downloadFailureLines: Record<DownloadErrorKind, string> = {
  network: "Couldn't download. Check your connection.",
  timed_out: "Couldn't download. Check your connection.",
  no_space: "Not enough space to download.",
  folder_unwritable: "Couldn't save the game. Restart your Mac and try again.",
  disk: tryAgain,
  not_signed_in: "Sign in again to download.",
  store: "Sign in again to download.",
  not_offered: "Use the Google account that owns the game.",
  refused: "Couldn't download. Try again later.",
  busy: "Busy right now. Try again in a moment.",
  terms_not_accepted: "Accept Google Play's terms to download.",
  terms_changed: "Accept Google Play's terms to download.",
  unknown_version: "Choose another version.",
  bad_name: "Choose another version.",
  // Never shown: the header turns this into Play.
  already_installed: tryAgain,
  check_failed: tryAgain,
  not_checked_in: tryAgain,
  unusable: tryAgain,
  internal: tryAgain,
  forbidden: tryAgain,
  cancelled: tryAgain,
  window: tryAgain,
  unknown: tryAgain,
};

/** Nasir's wording (2026-12-18) for a greyed Play whose reason the player can't fix from the launcher. */
export const PLAY_OFF = "Playing isn't available yet";
export const VERSION_NOT_PLAYABLE = "This version can't be played yet";
export const ALREADY_RUNNING = "Minecraft is already running";

export const STOP = "Stop";
export const STOPPING = "Stopping";

/** The tooltip of a greyed Play, for each state of the game check other than ready. */
export function playOffReason(state: Exclude<GameState["state"], "ready">): string {
  switch (state) {
    case "playing":
      return ALREADY_RUNNING;
    case "no_recipe":
      return VERSION_NOT_PLAYABLE;
    default:
      return PLAY_OFF;
  }
}

/** The line shown when a game ends, or null when the player ended it. */
export const gameEndLines: Record<GameOutcome, string | null> = {
  quit: null,
  stopped: null,
  crashed: "The game closed unexpectedly",
  incompatible: "This version can't be played on this Mac",
};

/** The line for a launch that failed for a reason the game check doesn't give. */
export function launchFailure(kind: GameErrorKind): string {
  return kind === "unknown_profile"
    ? "This profile no longer exists. Choose another profile."
    : "Couldn't start the game. Try again.";
}

export const STOP_FAILED = "Couldn't stop the game. Try again.";

/** The disclosure that holds the game's log, and the crash line's step into it. */
export const DETAILS = "Details";
/** The open log's accessible name. */
export const GAME_LOG = "Game log";
/** The open log before the game has written anything. */
export const LOG_EMPTY = "No lines yet";
