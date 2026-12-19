import type { ProfileErrorKind } from "../ipc/profiles";
import type { DownloadErrorKind } from "../ipc/versions";

export const NOT_DOWNLOADED = "Not downloaded";
export const NO_VERSION = "No version";
export const DOWNLOADING = "Downloading";

/** Whether `version` is missing from this Mac. An unknown installed list claims nothing. */
export function notDownloaded(version: string | null, installed: readonly string[] | null): boolean {
  return version !== null && installed !== null && !installed.includes(version);
}

/** A profile's second line in the sidebar. `downloading` names the version being downloaded, if one is. */
export function versionLine(
  version: string | null,
  installed: readonly string[] | null,
  downloading: string | null = null,
): string {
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

/** Said everywhere for a version the backend refuses as already there while the installed list doesn't hold it. */
export const VERSION_UNUSABLE = "This version can't be used. Choose another version.";

const tryAgain = "Download failed. Try again.";

/**
 * The profile header's line for a failed download: one sentence saying what the player can do. The Download button is
 * the retry, so no line asks for one. Get the game keeps its own, longer copy in downloadText.ts.
 */
export const downloadFailureLines: Record<DownloadErrorKind, string> = {
  network: "Couldn't download. Check your connection.",
  timed_out: "Couldn't download. Check your connection.",
  no_space: "Not enough space to download.",
  disk: "Not enough space to download.",
  not_signed_in: "Sign in again to download.",
  store: "Sign in again to download.",
  not_offered: "Use the Google account that owns the game.",
  refused: "Google Play refused the download. Try again later.",
  busy: "Wait for the other download to finish.",
  terms_not_accepted: "Accept Google Play's terms to download.",
  terms_changed: "Accept Google Play's terms to download.",
  unknown_version: "Choose another version.",
  bad_name: "Choose another version.",
  already_installed: VERSION_UNUSABLE,
  check_failed: tryAgain,
  not_checked_in: tryAgain,
  unusable: tryAgain,
  internal: tryAgain,
  forbidden: tryAgain,
  cancelled: tryAgain,
  window: tryAgain,
  unknown: tryAgain,
};
