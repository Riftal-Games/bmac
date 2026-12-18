import type { RemoteVersion } from "../ipc/versions";

/** What the version picker offers: versions on this Mac, then ones to download. */
export type VersionChoices = { installed: readonly string[]; available: readonly string[] };

/**
 * Installed first, then the remote releases that run on this Mac and are not installed. The remote list is asked for
 * without betas and unsupported versions already; filtering again keeps them out should the backend send one.
 */
export function versionChoices(
  installed: readonly string[] | null,
  remote: readonly RemoteVersion[] | null,
): VersionChoices {
  const onMac = installed ?? [];
  const available = (remote ?? [])
    .filter(({ beta, runsOnThisMac, name }) => !beta && runsOnThisMac && !onMac.includes(name))
    .map(({ name }) => name);
  return { installed: onMac, available };
}
