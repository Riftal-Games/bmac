import type { DownloadErrorKind } from "../ipc/versions";
import type { DownloadState, FileProgress } from "./useDownload";

const tryAgain = "Something unexpected went wrong. Retry the download.";
const reviewTerms = "Review and accept Google Play's terms, then download again.";

export const downloadFailures: Record<DownloadErrorKind, { title: string; body: string }> = {
  no_space: {
    title: "Not enough disk space",
    body: "Free up some space on this Mac, then retry.",
  },
  network: {
    title: "Couldn't reach Google Play",
    body: "Check your internet connection, then retry. The download picks up where it stopped.",
  },
  timed_out: { title: "Google Play took too long", body: "Check your internet connection, then retry." },
  check_failed: {
    title: "A downloaded file didn't check out",
    body: "A file wasn't the one Google Play described, so bmac didn't use it. Retry to download it again.",
  },
  terms_not_accepted: {
    title: "Google Play's terms aren't accepted",
    body: reviewTerms,
  },
  terms_changed: { title: "Google changed its terms", body: reviewTerms },
  not_signed_in: {
    title: "Not signed in to Google Play",
    body: "bmac has no usable account token. Sign out, sign in with Google again, then retry.",
  },
  not_checked_in: {
    title: "Google Play isn't set up yet",
    body: "Wait until Google Play is set up, then retry.",
  },
  not_offered: {
    title: "Google Play doesn't offer this version",
    body: "This account may not own Minecraft, or Google Play no longer offers this version to it.",
  },
  refused: {
    title: "Google Play refused the download",
    body: "Try again later, or sign out and sign in again.",
  },
  store: {
    title: "Couldn't use the Keychain",
    body: "bmac couldn't read the account token from the macOS Keychain. If a Keychain prompt appeared, allow it, then retry.",
  },
  unknown_version: {
    title: "This version isn't in the list any more",
    body: "Refresh the version list and pick another version.",
  },
  bad_name: { title: "bmac can't use this version name", body: "Pick another version from the list." },
  already_installed: {
    title: "This version is already downloaded",
    body: "It's already in bmac's versions folder, so nothing was downloaded.",
  },
  busy: {
    title: "Another download is running",
    body: "bmac downloads one version at a time. Wait for the other download to finish, then retry.",
  },
  disk: {
    title: "Couldn't check the disk",
    body: "bmac couldn't read this Mac's free space or a file it had just downloaded. Retry in a moment.",
  },
  folder_unwritable: {
    title: "Couldn't save the files",
    body: "bmac couldn't write to its folder in Application Support. Restart your Mac, then retry.",
  },
  unusable: {
    title: "Google Play sent something bmac can't use",
    body: "Retry in a moment. If it keeps happening, this version may not download yet.",
  },
  internal: { title: "The download stopped unexpectedly", body: tryAgain },
  forbidden: { title: "This window can't download", body: "Downloads start from bmac's main window only." },
  cancelled: { title: "The download stopped", body: tryAgain },
  window: { title: "The download didn't finish", body: tryAgain },
  unknown: { title: "The download didn't finish", body: tryAgain },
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

const apkLabels: Readonly<Record<string, string>> = {
  "base.apk": "Game",
  "split_install_pack.apk": "Asset pack",
};

/**
 * The short name the download card gives the file a progress event names: the game and its asset pack by what they
 * are, every launch file by one label, any other APK without `.apk`, and a source the card doesn't know as it is.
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
