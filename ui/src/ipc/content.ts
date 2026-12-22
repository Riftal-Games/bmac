import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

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
 * Why a content command, or one file of an import, failed: `unknown_profile` for an id no profile has,
 * `unknown_item` for a world or pack that is not there, `disk` for a folder bmac cannot read, `unusable` for a file
 * bmac cannot use, `not_content` for a file that holds no world or pack, `unsupported_content` for a pack of a kind
 * bmac does not import, `too_large`, `no_space`, `playing` while a game runs, `forbidden`, or `unknown` for anything
 * outside that contract. The backend's own text is never passed on.
 */
export type ContentErrorKind = (typeof contentKinds)[number] | "unknown";

const contentKinds = [
  "unknown_profile",
  "unknown_item",
  "disk",
  "unusable",
  "forbidden",
  "not_content",
  "unsupported_content",
  "too_large",
  "no_space",
  "playing",
] as const;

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

/** One world or pack an import added. It holds no path. */
export type Added = { kind: ContentItemKind; id: string; name: string };

/** What an import added, and why each file that failed did, both in the order the files were picked. */
export type ImportResult = { added: Added[]; failures: ContentErrorKind[] };

const itemKinds = ["world", ...packKinds] as const;

function toAdded(wire: unknown): Added {
  const { kind, id, name } = (wire ?? {}) as Record<string, unknown>;
  const known = itemKinds.find((each) => each === kind);
  if (known === undefined || typeof id !== "string" || typeof name !== "string") {
    throw "unknown" satisfies ContentErrorKind;
  }
  return { kind: known, id, name };
}

async function importWith(command: string, profileId: string): Promise<ImportResult | null> {
  const wire = await call(command, { profileId });
  if (wire === null) return null;
  const { added, failures } = (wire ?? {}) as Record<string, unknown>;
  if (!Array.isArray(added) || !Array.isArray(failures)) throw "unknown" satisfies ContentErrorKind;
  return { added: added.map(toAdded), failures: failures.map(toKind) };
}

/**
 * Has the backend open the file panel and import what the player picks into profile `profileId`. `null` when they
 * cancel. Rejects with a {@link ContentErrorKind}.
 */
export function contentImport(profileId: string): Promise<ImportResult | null> {
  return importWith("content_import", profileId);
}

/**
 * Imports into profile `profileId` the files last dropped on the window, which the backend keeps. `null` when it has
 * none: no drop, one already taken, or one too old. Rejects with a {@link ContentErrorKind}.
 */
export function contentImportDropped(profileId: string): Promise<ImportResult | null> {
  return importWith("content_import_dropped", profileId);
}

/** A step of files being dragged over the window. */
export type ContentDrag = "enter" | "leave" | "drop";

/**
 * Tells `handler` as files are dragged onto the window, off it, or dropped on it. A drag that carries no file is not
 * reported. Tauri's events hold the files' full paths; none of them leaves this function. Resolves to what stops the
 * listening, and rejects with `unknown` if it cannot listen.
 */
export async function onContentDrag(handler: (drag: ContentDrag) => void): Promise<() => void> {
  let listening = true;
  let unlisten: () => void;
  try {
    unlisten = await getCurrentWebviewWindow().onDragDropEvent(({ payload }) => {
      if (!listening || payload.type === "over") return;
      if (payload.type === "leave") handler("leave");
      else if (payload.paths.length > 0) handler(payload.type);
      else if (payload.type === "drop") handler("leave");
    });
  } catch {
    // Tauri registers its four events one by one, so some can outlive a failure.
    listening = false;
    throw "unknown" satisfies ContentErrorKind;
  }
  return () => {
    listening = false;
    // Tauri's unlisten is a promise whatever its type says; nothing can be done if it fails.
    Promise.resolve(unlisten()).catch(() => {});
  };
}

/**
 * Deletes the `kind` item `id` of profile `profileId`. There is no undo and the backend does not ask first. Rejects
 * with a {@link ContentErrorKind}.
 */
export async function contentDelete(profileId: string, kind: ContentItemKind, id: string): Promise<void> {
  await call("content_delete", { profileId, kind, id });
}
