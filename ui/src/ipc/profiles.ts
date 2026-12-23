import { invoke } from "@tauri-apps/api/core";

/** A game window's content size, in points. */
export type WindowSize = { width: number; height: number };

/**
 * One launcher profile. `version` is `null` until the profile has a game version; `window` is `null` while its game
 * opens at the default size. It holds no path.
 */
export type Profile = { id: string; name: string; version: string | null; window: WindowSize | null };

/**
 * Why a profile command failed: the backend's `ErrorKind` for profiles, or `unknown` for anything outside that
 * contract. The backend's own text is never passed on. `bad_profile_name` is a name that is empty, too long or
 * draws nothing; `bad_name` is a version that is not a plain version name; `unknown_profile` is an id no profile
 * has, as when another bmac deleted it; `last_profile` refuses deleting the only profile; `bad_window_size` is a
 * window size outside the backend's limits. `playing` refuses a duplicate or a delete while a game runs; a failed
 * copy is `folder_unwritable`, `no_space`, `changed` when the source changed while it was copied, or `uncopyable`
 * when it is, or holds, a link or a special file.
 */
export type ProfileErrorKind = (typeof profileKinds)[number] | "unknown";

const profileKinds = [
  "bad_profile_name",
  "unknown_profile",
  "last_profile",
  "bad_name",
  "bad_window_size",
  "playing",
  "folder_unwritable",
  "no_space",
  "changed",
  "uncopyable",
  "disk",
  "unusable",
  "forbidden",
] as const;

function toKind(error: unknown): ProfileErrorKind {
  return profileKinds.find((kind) => kind === error) ?? "unknown";
}

// An absent size is the default one, as `null` is.
function toWindowSize(wire: unknown): WindowSize | null {
  if (wire === null || wire === undefined) return null;
  const { width, height } = wire as Record<string, unknown>;
  if (!Number.isInteger(width) || !Number.isInteger(height)) throw "unknown" satisfies ProfileErrorKind;
  return { width: width as number, height: height as number };
}

// Builds a fresh profile from the four known fields, so nothing else the backend sends reaches a component.
function toProfile(wire: unknown): Profile {
  const { id, name, version, window } = (wire ?? {}) as Record<string, unknown>;
  if (typeof id !== "string" || typeof name !== "string") throw "unknown" satisfies ProfileErrorKind;
  if (version !== null && typeof version !== "string") throw "unknown" satisfies ProfileErrorKind;
  return { id, name, version, window: toWindowSize(window) };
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

/**
 * Saves the size the game of the profile `id` opens at; `null` is the default. Rejects with a
 * {@link ProfileErrorKind}.
 */
export async function profilesSetWindow(id: string, window: WindowSize | null): Promise<Profile> {
  return toProfile(await call("profiles_set_window", { id, window }));
}

/**
 * Makes a new profile from the profile `id`, with its worlds, packs and game options; it takes seconds for a large
 * one. Rejects with a {@link ProfileErrorKind}.
 */
export async function profilesDuplicate(id: string): Promise<Profile> {
  return toProfile(await call("profiles_duplicate", { id }));
}

/**
 * Deletes the profile `id` with its worlds, packs and everything else bmac keeps for it, for good. Rejects with a
 * {@link ProfileErrorKind}: `last_profile` for the only profile and `playing` while any profile's game runs.
 * `folder_unwritable` and `no_space` leave the profile as it was; after `disk` it may be gone and some of its files
 * not, so read the list again.
 */
export async function profilesDeleteWithData(id: string): Promise<void> {
  await call("profiles_delete", { id, withData: true });
}
