import type { GoogleAccountState } from "../google/useGoogleAccount";
import { downloadBlock, type Terms } from "../versions/downloadBlock";
import type { DownloadState } from "../versions/useDownload";
import { CHOOSE_VERSION, downloadFailureLines } from "./profileText";

/** Nasir's wording (2026-12-18) for the greyed Play until launching exists. */
export const PLAY_OFF = "Playing isn't available yet";
export const SIGN_IN_LINE = "Use the Google account that owns the game.";

/**
 * Why the header's Download is off or what went wrong, in one line. `beside` lines sit next to the picker as in A5;
 * the others go under the header with their step, if any.
 */
export type Reason = {
  text: string;
  tone: "muted" | "warning" | "danger";
  beside: boolean;
  action: "review" | "retry" | null;
  alert: boolean;
};

export type MainAction =
  | { kind: "checking" }
  | { kind: "sign_in"; waiting: boolean }
  | { kind: "play" }
  | { kind: "download"; off: boolean; busy: boolean; running: boolean; reason: Reason | null };

const downloadAction = (
  off: boolean,
  { busy = false, running = false, reason = null }: { busy?: boolean; running?: boolean; reason?: Reason | null } = {},
): MainAction => ({ kind: "download", off, busy, running, reason });

const line = (text: string, tone: Reason["tone"], extra: Partial<Reason> = {}): Reason => ({
  text,
  tone,
  beside: false,
  action: null,
  alert: false,
  ...extra,
});

/**
 * The profile header's main action (ADR-008): Sign in to play while signed out, Play for an installed version, else
 * Download with the reason it is off, if it is.
 */
export function mainAction({
  account,
  terms,
  download,
  version,
  installed,
}: {
  account: GoogleAccountState;
  terms: Terms;
  download: DownloadState;
  version: string | null;
  installed: readonly string[] | null;
}): MainAction {
  if (account.status === "loading") return { kind: "checking" };
  if (account.status === "signed_out" || account.status === "signing_in") {
    return { kind: "sign_in", waiting: account.status === "signing_in" };
  }
  if (version === null) {
    return downloadAction(true, { reason: line(CHOOSE_VERSION, "muted", { beside: true }) });
  }
  if (installed?.includes(version)) return { kind: "play" };

  const mine = download.status !== "idle" && download.name === version ? download : null;
  if (mine?.status === "running") return downloadAction(true, { busy: true, running: true });
  // Refused because the version is complete on this Mac; the installed list read again soon holds it too.
  if (mine?.status === "failed" && mine.kind === "already_installed") return { kind: "play" };
  // Finished, but the installed list that turns this into Play hasn't answered yet. An unreadable list never will.
  if (mine?.status === "finished") {
    return installed === null ? { kind: "play" } : downloadAction(true, { busy: true });
  }

  const block = downloadBlock(account, terms, download);
  if (block?.waiting) return downloadAction(true, { busy: true });
  if (block) {
    const reason =
      block.action === "review"
        ? line(block.text, "warning", { action: "review" })
        : block.action === "retry"
          ? line(block.text, "danger", { action: "retry", alert: true })
          : line(block.text, "muted");
    return downloadAction(true, { reason });
  }

  if (mine?.status === "failed") {
    // Terms failures are read again by the frame, and the terms' own reason replaces this one.
    if (mine.kind !== "terms_not_accepted" && mine.kind !== "terms_changed") {
      return downloadAction(false, { reason: line(downloadFailureLines[mine.kind], "danger", { alert: true }) });
    }
  }
  return downloadAction(false);
}
