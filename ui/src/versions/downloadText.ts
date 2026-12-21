import type { DownloadErrorKind } from "../ipc/versions";
import type { DownloadState, FileProgress } from "./useDownload";

const retry = "Retry the download.";
const acceptTerms = "Accept Google Play's terms, then retry.";

/**
 * A failed download's title and the one thing to do about it. Network, refused, check and unusable failures, and the
 * unexpected ones, can come from Google Play or from a launch-file host, and the failed event doesn't say which, so
 * their texts name neither.
 */
export const downloadFailures: Record<DownloadErrorKind, { title: string; body: string }> = {
  no_space: { title: "Not enough disk space", body: "Free up space on this Mac, then retry." },
  network: { title: "Connection problem", body: "Check your internet connection, then retry." },
  timed_out: { title: "The download took too long", body: "Check your internet connection, then retry." },
  check_failed: { title: "A file didn't download correctly", body: retry },
  terms_not_accepted: { title: "Google Play's terms aren't accepted", body: acceptTerms },
  terms_changed: { title: "Google changed its terms", body: acceptTerms },
  not_signed_in: { title: "Not signed in to Google Play", body: "Sign out, sign in again, then retry." },
  not_checked_in: { title: "Google Play isn't set up yet", body: "Wait until Google Play is set up, then retry." },
  not_offered: {
    title: "Google Play doesn't offer this version",
    body: "Sign in with the Google account that owns the game.",
  },
  refused: { title: "The download was refused", body: "Retry later." },
  store: { title: "Couldn't use the Keychain", body: "If a Keychain prompt appears, allow it, then retry." },
  unknown_version: { title: "This version isn't in the list any more", body: "Choose another version." },
  bad_name: { title: "This version name can't be used", body: "Choose another version." },
  already_installed: { title: "This version is already downloaded", body: "Press Play to start it." },
  busy: { title: "Another download is running", body: "Wait for it to finish, then retry." },
  disk: { title: "Couldn't check the disk", body: "Retry in a moment." },
  folder_unwritable: { title: "Couldn't save the files", body: "Restart your Mac, then retry." },
  unusable: { title: "The download can't be used", body: "Retry in a moment." },
  internal: { title: "The download stopped unexpectedly", body: retry },
  forbidden: { title: "This window can't download", body: "Download from the main window." },
  cancelled: { title: "The download stopped", body: retry },
  window: { title: "The download didn't finish", body: retry },
  unknown: { title: "The download didn't finish", body: retry },
};

/** What the frame's live region says: a start, an end or a cancel, never a progress tick. */
export function downloadAnnouncement(state: DownloadState): string {
  switch (state.status) {
    case "idle":
      return "";
    case "running":
      return state.cancelling ? `Cancelling the download of ${state.name}.` : `Downloading ${state.name}.`;
    case "finished":
      return `${state.name} is downloaded.`;
    case "failed":
      // A version that turns out installed becomes Play, which needs no words.
      if (state.kind === "already_installed") return "";
      return `${state.name} didn't download. ${downloadFailures[state.kind].title}.`;
    case "cancelled":
      return `The download of ${state.name} was cancelled.`;
  }
}

/** A placeholder until Nasir picks the word. */
export const OTHER_FILES = "Other files";

// The source ids launcher-core's progress events give a recipe version's launch files.
const launchFiles: ReadonlySet<string> = new Set(["playfab", "graphics", "mod", "libmaesdk"]);

// The native split holds the game's own code, so it counts as the game.
const apkLabels: Readonly<Record<string, string>> = {
  "base.apk": "Game",
  "split_config.arm64_v8a.apk": "Game",
  "split_install_pack.apk": "Asset pack",
};

/**
 * The short name the download card gives the file a progress event names: the game, its native split and its asset
 * pack by what they are, every launch file by one label, any other APK without `.apk`, and a source the card doesn't
 * know as it is.
 */
export function fileLabel(file: string): string {
  if (launchFiles.has(file)) return OTHER_FILES;
  return apkLabels[file] ?? (file.endsWith(".apk") ? file.slice(0, -".apk".length) : file);
}

/**
 * The whole download's bytes: every file's done against the planned total, or the sum of the known file totals
 * without a plan. A plan that counts less than the files already known gives way to them.
 */
export function overall(files: readonly FileProgress[], planned: number | null): { done: number; total: number } {
  let done = 0;
  let known = 0;
  for (const file of files) {
    done += file.done;
    known += file.total;
  }
  return { done, total: Math.max(planned ?? 0, known) };
}

/** The download card's byte count, such as "120 MB of 770 MB". */
export function progressText(done: number, total: number): string {
  return `${formatBytes(done)} of ${formatBytes(total)}`;
}

export function formatBytes(bytes: number): string {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(2)} GB`;
  if (bytes >= 1e6) return `${Math.round(bytes / 1e6)} MB`;
  if (bytes >= 1e3) return `${Math.round(bytes / 1e3)} KB`;
  return `${bytes} B`;
}
