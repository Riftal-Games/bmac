import { playFailures } from "../google/playText";
import type { GoogleAccountState } from "../google/useGoogleAccount";
import type { useGoogleTerms } from "../google/useGoogleTerms";
import type { DownloadState } from "./useDownload";

export type Terms = ReturnType<typeof useGoogleTerms>;

/**
 * Why a new download can't start, and the step that unblocks it here, if there is one. `waiting` marks a check that
 * ends by itself, so a screen may show it as busy rather than as a reason.
 */
export type Block = { text: string; action: "review" | "retry" | null; waiting: boolean };

export const TERMS_REQUIRED = "Accept Google Play's terms to download";
export const WAIT_FOR_DELETE = "Wait for the delete to finish";

/**
 * Why a new download can't start, or null when it can, for the profile header.
 * Downloads never answer Google Play's terms themselves. `deleting` is whether a version is being deleted.
 */
export function downloadBlock(
  account: GoogleAccountState,
  terms: Terms,
  download: DownloadState,
  deleting = false,
): Block | null {
  const only = (text: string): Block => ({ text, action: null, waiting: false });
  const waiting = (text: string): Block => ({ text, action: null, waiting: true });
  if (download.status === "running") return only(`${download.name} is downloading. One version downloads at a time.`);
  switch (account.status) {
    case "loading":
      return waiting("Checking your Google account…");
    case "error":
      return only("Couldn't check the Google account. Retry it in the sidebar.");
    case "signed_out":
      return only("Sign in to download.");
    case "signing_in":
      return only("Finish signing in to Google to download.");
    case "signing_out":
      return waiting("Signing out of Google.");
    case "signed_in":
      break;
  }
  if (terms.termsRequired) {
    const action = terms.state.status === "required" ? "review" : null;
    return { text: TERMS_REQUIRED, action, waiting: false };
  }
  if (terms.state.status === "check_failed") {
    return { text: `Couldn't set up Google Play. ${playFailures[terms.state.kind]}`, action: "retry", waiting: false };
  }
  if (!terms.ready) return waiting("Checking Google Play…");
  return deleting ? only(WAIT_FOR_DELETE) : null;
}
