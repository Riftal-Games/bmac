import type { DownloadErrorKind } from "../ipc/versions";
import { VERSION_UNUSABLE } from "../library/profileText";
import type { DownloadState } from "./useDownload";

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
    title: "Couldn't save the files",
    body: "bmac couldn't write to its folder in Application Support. Check the disk, then retry.",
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

export type CopyResult = "copied" | "failed" | null;

/**
 * How a download refused as already installed turned out: `pending` until the installed list answers, `installed`
 * when it holds the version, `unusable` when it doesn't.
 */
export type Refusal = "pending" | "installed" | "unusable";

/** What the frame's live region says: a start, an end or a copy, never a progress tick. */
export function downloadAnnouncement(state: DownloadState, copied: CopyResult, refusal: Refusal | null = null): string {
  switch (state.status) {
    case "idle":
      return "";
    case "running":
      return state.cancelling ? `Cancelling the download of ${state.name}.` : `Downloading ${state.name}.`;
    case "finished":
      if (copied === "copied") return "Path copied.";
      if (copied === "failed") return "Couldn't copy the path. Select it and copy it by hand.";
      return `${state.name} is downloaded.`;
    case "failed":
      // A version that turns out installed becomes Play, which needs no words.
      if (state.kind === "already_installed") return refusal === "unusable" ? VERSION_UNUSABLE : "";
      return `${state.name} didn't download. ${downloadFailures[state.kind].title}.`;
    case "cancelled":
      return `The download of ${state.name} was cancelled.`;
  }
}

/** Where launcher-core keeps a version's APKs, next to its `versions` folder; null when `path` isn't laid out so. */
export function downloadsFolder(path: string, name: string): string | null {
  const suffix = `/versions/${name}`;
  return path.endsWith(suffix) ? `${path.slice(0, -suffix.length)}/downloads/${name}` : null;
}

export function formatBytes(bytes: number): string {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(2)} GB`;
  if (bytes >= 1e6) return `${Math.round(bytes / 1e6)} MB`;
  if (bytes >= 1e3) return `${Math.round(bytes / 1e3)} KB`;
  return `${bytes} B`;
}
