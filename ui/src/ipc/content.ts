import { invoke } from "@tauri-apps/api/core";

/**
 * One world in a profile. `lastPlayed` is Unix seconds, or `null` for a world never saved; `hasIcon` says whether
 * the world has a preview picture. It holds no path.
 */
export type World = { id: string; name: string; lastPlayed: number | null; hasIcon: boolean };

const packKinds = ["resource_pack", "behavior_pack"] as const;

export type PackKind = (typeof packKinds)[number];

/** What an icon can belong to, as the backend names it. */
export type ContentItemKind = "world" | PackKind;

/**
 * One pack in a profile. `version` is `null` when the pack's manifest gives none; `hasIcon` says whether the pack has
 * a picture. It holds no path.
 */
export type Pack = { kind: PackKind; id: string; name: string; version: string | null; hasIcon: boolean };

/**
 * Why a content command failed: `unknown_profile` for an id no profile has, `unknown_item` for a world or pack that
 * is not there, `disk` for a folder bmac cannot read, `unusable` for a profiles file bmac cannot read, `forbidden`,
 * or `unknown` for anything outside that contract. The backend's own text is never passed on.
 */
export type ContentErrorKind = (typeof contentKinds)[number] | "unknown";

const contentKinds = ["unknown_profile", "unknown_item", "disk", "unusable", "forbidden"] as const;

function toKind(error: unknown): ContentErrorKind {
  return contentKinds.find((kind) => kind === error) ?? "unknown";
}

// Each item is built afresh from its known fields, so nothing else the backend sends reaches a component.
function toWorld(wire: unknown): World {
  const { id, name, lastPlayed, hasIcon } = (wire ?? {}) as Record<string, unknown>;
  if (typeof id !== "string" || typeof name !== "string" || typeof hasIcon !== "boolean") {
    throw "unknown" satisfies ContentErrorKind;
  }
  if (lastPlayed !== null && !Number.isFinite(lastPlayed)) throw "unknown" satisfies ContentErrorKind;
  return { id, name, lastPlayed: lastPlayed as number | null, hasIcon };
}

function toPack(wire: unknown): Pack {
  const { kind, id, name, version, hasIcon } = (wire ?? {}) as Record<string, unknown>;
  const known = packKinds.find((each) => each === kind);
  if (known === undefined || typeof id !== "string" || typeof name !== "string" || typeof hasIcon !== "boolean") {
    throw "unknown" satisfies ContentErrorKind;
  }
  if (version !== null && typeof version !== "string") throw "unknown" satisfies ContentErrorKind;
  return { kind: known, id, name, version, hasIcon };
}

async function call(command: string, args: Record<string, unknown>): Promise<unknown> {
  try {
    return await invoke<unknown>(command, args);
  } catch (error) {
    throw toKind(error);
  }
}

/** The worlds of profile `profileId`, newest played first. Rejects with a {@link ContentErrorKind}. */
export async function contentWorlds(profileId: string): Promise<World[]> {
  const wire = await call("content_worlds", { profileId });
  if (!Array.isArray(wire)) throw "unknown" satisfies ContentErrorKind;
  return wire.map(toWorld);
}

/** The resource and behaviour packs of profile `profileId`, by name. Rejects with a {@link ContentErrorKind}. */
export async function contentPacks(profileId: string): Promise<Pack[]> {
  const wire = await call("content_packs", { profileId });
  if (!Array.isArray(wire)) throw "unknown" satisfies ContentErrorKind;
  return wire.map(toPack);
}

const imageUrl = /^data:image\/(?:jpeg|png);base64,/;

/**
 * The picture of the `kind` item `id` in profile `profileId`, as a JPEG or PNG data URL, or `null` when it has none.
 * Rejects with a {@link ContentErrorKind}, `unknown` for any other URL, so no answer can make the page fetch one.
 */
export async function contentIcon(profileId: string, kind: ContentItemKind, id: string): Promise<string | null> {
  const wire = await call("content_icon", { profileId, kind, id });
  if (wire === null) return null;
  if (typeof wire !== "string" || !imageUrl.test(wire)) throw "unknown" satisfies ContentErrorKind;
  return wire;
}
