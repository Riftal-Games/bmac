import type { GameErrorKind, GameOutcome, GameState } from "../ipc/game";
import type { ProfileErrorKind } from "../ipc/profiles";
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
 * the retry, so no line asks for one. Get the game keeps its own, longer copy in downloadText.ts.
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
  refused: "Google Play refused the download. Try again later.",
  busy: "Wait for the other download to finish.",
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
