import { Channel, invoke } from "@tauri-apps/api/core";

/** One downloadable game version, as listed by `bmac versions remote`. */
export type RemoteVersion = {
  name: string;
  code: number;
  beta: boolean;
  runsOnThisMac: boolean;
};

type RemoteVersionWire = {
  name: string;
  code: number;
  beta: boolean;
  runs_on_this_mac: boolean;
};

/**
 * The remote version list, newest first. With `all` false it holds only releases that run on
 * this Mac; with `all` true it holds every version, betas and unsupported ones included.
 * Rejects with the backend's error message as a string.
 */
export async function versionsRemote(all: boolean): Promise<RemoteVersion[]> {
  const versions = await invoke<RemoteVersionWire[]>("versions_remote", { all });
  return versions.map(({ name, code, beta, runs_on_this_mac }) => ({
    name,
    code,
    beta,
    runsOnThisMac: runs_on_this_mac,
  }));
}

/** Why listing the installed versions failed, or `unknown` for anything outside the backend's contract. */
export type InstalledErrorKind = "forbidden" | "disk" | "unknown";

/**
 * The names of the game versions installed in bmac's data folder, newest first. Entries without a string name are
 * dropped. Rejects with an {@link InstalledErrorKind}; the backend's own text is never passed on.
 */
export async function versionsInstalled(): Promise<string[]> {
  let wire: unknown;
  try {
    wire = await invoke<unknown>("versions_installed");
  } catch (error) {
    throw error === "forbidden" || error === "disk" ? error : ("unknown" satisfies InstalledErrorKind);
  }
  if (!Array.isArray(wire)) throw "unknown" satisfies InstalledErrorKind;
  return wire.flatMap((entry: unknown) => {
    const { name } = (entry ?? {}) as Record<string, unknown>;
    return typeof name === "string" ? [name] : [];
  });
}

/** Why a download failed: the backend's `ErrorKind`, or `unknown` for anything outside that contract. */
export type DownloadErrorKind = (typeof downloadKinds)[number] | "unknown";

const downloadKinds = [
  "forbidden",
  "cancelled",
  "timed_out",
  "refused",
  "network",
  "store",
  "window",
  "not_signed_in",
  "not_checked_in",
  "terms_not_accepted",
  "terms_changed",
  "not_offered",
  "unknown_version",
  "already_installed",
  "bad_name",
  "busy",
  "no_space",
  "check_failed",
  "disk",
  "folder_unwritable",
  "unusable",
  "internal",
] as const;

function toDownloadKind(wire: unknown): DownloadErrorKind {
  return downloadKinds.find((kind) => kind === wire) ?? "unknown";
}

/**
 * What a download reports: `started`, then `planned` once with the file count and bytes of the whole download when
 * the plan is known, then `progress` per file (a file's first has `done` 0) and `extracting`, then exactly one of
 * `finished`, `failed` and `cancelled`.
 */
export type DownloadEvent =
  | { event: "started" }
  | { event: "planned"; files: number; total: number }
  | { event: "progress"; file: string; done: number; total: number }
  | { event: "extracting" }
  | { event: "finished" }
  | { event: "failed"; kind: DownloadErrorKind }
  | { event: "cancelled" };

// Builds a fresh event from the known fields only, so nothing else the backend sends reaches a component: a finished
// download's folder and leftover APKs stay behind, since the player can't act on them.
function toEvent(wire: unknown): DownloadEvent | null {
  const { event, file, files, done, total, kind } = (wire ?? {}) as Record<string, unknown>;
  switch (event) {
    case "started":
    case "extracting":
    case "finished":
    case "cancelled":
      return { event };
    case "planned":
      if (typeof files !== "number" || typeof total !== "number") return null;
      return { event, files, total };
    case "progress":
      if (typeof file !== "string" || typeof done !== "number" || typeof total !== "number") return null;
      return { event, file, done, total };
    case "failed":
      return { event, kind: toDownloadKind(kind) };
    default:
      return null;
  }
}

/**
 * Downloads the version `name` from Google Play, sending each event to `onEvent`, and resolves after the last one.
 * Rejects with a {@link DownloadErrorKind} at once, sending no event, when it cannot start: `busy` while another
 * download, a delete or an import runs. Retrying a failed download resumes its partly downloaded files.
 */
export async function versionsDownload(name: string, onEvent: (event: DownloadEvent) => void): Promise<void> {
  const channel = new Channel<unknown>();
  channel.onmessage = (wire) => {
    const event = toEvent(wire);
    if (event) onEvent(event);
  };
  try {
    await invoke<null>("versions_download", { name, onEvent: channel });
  } catch (error) {
    throw toDownloadKind(error);
  }
}

/**
 * Asks the running download of `name` to stop. It then ends `cancelled`, or still `finished` when it was already
 * extracting. Resolves to whether a download of `name` was running.
 */
export async function versionsDownloadCancel(name: string): Promise<boolean> {
  try {
    return (await invoke<unknown>("versions_download_cancel", { name })) === true;
  } catch (error) {
    throw toDownloadKind(error);
  }
}

/** Why a delete failed: the backend's `ErrorKind`, or `unknown` for anything outside that contract. */
export type VersionDeleteErrorKind = (typeof deleteKinds)[number] | "unknown";

const deleteKinds = [
  "forbidden",
  "bad_name",
  "unknown_version",
  "playing",
  "busy",
  "folder_unwritable",
  "disk",
  "internal",
] as const;

/**
 * Deletes the installed version `name`. It can take long: it waits for a profile copy, and up to 30 seconds for
 * another bmac. Rejects with a {@link VersionDeleteErrorKind}: `busy` while a download, an import or another delete
 * runs. After `disk` the version may be gone with some of its files left.
 */
export async function versionsDelete(name: string): Promise<void> {
  try {
    await invoke<null>("versions_delete", { name });
  } catch (error) {
    throw deleteKinds.find((kind) => kind === error) ?? ("unknown" satisfies VersionDeleteErrorKind);
  }
}

/** Why an import failed: the backend's `ErrorKind`, or `unknown` for anything outside that contract. */
export type VersionImportErrorKind = (typeof importKinds)[number] | "unknown";

const importKinds = [
  "forbidden",
  "busy",
  "not_a_version",
  "already_installed",
  "no_space",
  "folder_unwritable",
  "disk",
  "changed",
  "uncopyable",
  "too_large",
  "own_folder",
  "internal",
] as const;

/**
 * Opens a folder panel and installs the game version folder the player picks. Resolves to the version's name, or null
 * when they cancel. It can take minutes for a big folder. Rejects with a {@link VersionImportErrorKind}: `busy` while
 * a download, a delete or another import runs.
 */
export async function versionsImport(): Promise<string | null> {
  let wire: unknown;
  try {
    wire = await invoke<unknown>("versions_import");
  } catch (error) {
    throw importKinds.find((kind) => kind === error) ?? ("unknown" satisfies VersionImportErrorKind);
  }
  const name = importedName(wire);
  if (name === undefined) throw "unknown" satisfies VersionImportErrorKind;
  return name;
}

/** The imported version's name, null for a cancelled panel, or undefined for an answer that is neither. */
function importedName(wire: unknown): string | null | undefined {
  if (wire === null) return null;
  const { name } = (wire ?? {}) as Record<string, unknown>;
  return typeof name === "string" ? name : undefined;
}

const apkImportKinds = [
  ...importKinds,
  "missing_apk",
  "mixed_apks",
  "bad_apk",
  "other_app",
  "not_genuine",
  "not_signed_in",
  "terms_not_accepted",
  "terms_changed",
  "not_offered",
  "network",
  "unusable",
  "refused",
  "store",
] as const;

/**
 * Why an APK import failed. Only `missing_apk` has a `file`: the name a download gives the APK to add, such as
 * `split_install_pack.apk`. Anything outside the backend's contract is `unknown`.
 */
export type ApkImportError =
  | { kind: "missing_apk"; file: string }
  | { kind: Exclude<(typeof apkImportKinds)[number], "missing_apk"> | "unknown"; file: null };

// `split_` and `.apk` around a split id of at most 64 plain characters.
const apkFileName = /^[\w.-]{1,70}\.apk$/;

function toApkImportError(wire: unknown): ApkImportError {
  const { kind, file } = (wire ?? {}) as Record<string, unknown>;
  const known = apkImportKinds.find((each) => each === kind);
  if (known === undefined) return { kind: "unknown", file: null };
  if (known !== "missing_apk") return { kind: known, file: null };
  return typeof file === "string" && apkFileName.test(file) ? { kind: known, file } : { kind: "unknown", file: null };
}

/**
 * Opens a file panel and installs the game version in the APK files the player picks, once Google Play confirms the
 * signed-in account may download it. Resolves to the version's name, or null when they cancel. It can take minutes,
 * and can't be cancelled after the panel closes. Rejects with an {@link ApkImportError}: `busy` while a download, a
 * delete or another import runs.
 */
export async function versionsImportApks(): Promise<string | null> {
  let wire: unknown;
  try {
    wire = await invoke<unknown>("versions_import_apks");
  } catch (error) {
    throw toApkImportError(error);
  }
  const name = importedName(wire);
  if (name === undefined) throw toApkImportError(undefined);
  return name;
}
