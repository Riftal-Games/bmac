import { invoke } from "@tauri-apps/api/core";

/** One launcher profile. `version` is `null` until the profile has a game version. It holds no path. */
export type Profile = { id: string; name: string; version: string | null };

/**
 * Why a profile command failed: the backend's `ErrorKind` for profiles, or `unknown` for anything outside that
 * contract. The backend's own text is never passed on. `bad_profile_name` is a name that is empty, too long or
 * draws nothing; `bad_name` is a version that is not a plain version name; `unknown_profile` is an id no profile
 * has, as when another bmac deleted it; `last_profile` refuses deleting the only profile.
 */
export type ProfileErrorKind = (typeof profileKinds)[number] | "unknown";

const profileKinds = [
  "bad_profile_name",
  "unknown_profile",
  "last_profile",
  "bad_name",
  "disk",
  "unusable",
  "forbidden",
] as const;

function toKind(error: unknown): ProfileErrorKind {
  return profileKinds.find((kind) => kind === error) ?? "unknown";
}

// Builds a fresh profile from the three known fields, so nothing else the backend sends reaches a component.
function toProfile(wire: unknown): Profile {
  const { id, name, version } = (wire ?? {}) as Record<string, unknown>;
  if (typeof id !== "string" || typeof name !== "string") throw "unknown" satisfies ProfileErrorKind;
  if (version !== null && typeof version !== "string") throw "unknown" satisfies ProfileErrorKind;
  return { id, name, version };
}

async function call(command: string, args?: Record<string, unknown>): Promise<unknown> {
  try {
    return await (args ? invoke<unknown>(command, args) : invoke<unknown>(command));
  } catch (error) {
    throw toKind(error);
  }
}

/**
 * Every profile, in creation order. The first call on a data folder creates the default profile, so the list is
 * never empty. Rejects with a {@link ProfileErrorKind}.
 */
export async function profilesList(): Promise<Profile[]> {
  const wire = await call("profiles_list");
  if (!Array.isArray(wire)) throw "unknown" satisfies ProfileErrorKind;
  return wire.map(toProfile);
}

/** Creates a profile; `version` is `null` for one with no game version yet. Rejects with a {@link ProfileErrorKind}. */
export async function profilesCreate(name: string, version: string | null): Promise<Profile> {
  return toProfile(await call("profiles_create", { name, version }));
}

/** Renames the profile `id`. Rejects with a {@link ProfileErrorKind}. */
export async function profilesRename(id: string, name: string): Promise<Profile> {
  return toProfile(await call("profiles_rename", { id, name }));
}

/** Sets the game version of the profile `id`. Rejects with a {@link ProfileErrorKind}. */
export async function profilesSetVersion(id: string, version: string): Promise<Profile> {
  return toProfile(await call("profiles_set_version", { id, version }));
}

/** Deletes the profile `id`; `last_profile` when it is the only one. Rejects with a {@link ProfileErrorKind}. */
export async function profilesDelete(id: string): Promise<void> {
  await call("profiles_delete", { id });
}
