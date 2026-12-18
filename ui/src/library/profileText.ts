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
