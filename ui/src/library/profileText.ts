import type { ProfileErrorKind } from "../ipc/profiles";

export const NOT_DOWNLOADED = "Not downloaded";
export const NO_VERSION = "No version";

/** Whether `version` is missing from this Mac. An unknown installed list claims nothing. */
export function notDownloaded(version: string | null, installed: readonly string[] | null): boolean {
  return version !== null && installed !== null && !installed.includes(version);
}

/** A profile's second line in the sidebar. */
export function versionLine(version: string | null, installed: readonly string[] | null): string {
  if (version === null) return NO_VERSION;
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
