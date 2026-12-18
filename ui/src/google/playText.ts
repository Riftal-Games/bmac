import type { GooglePlayErrorKind } from "../ipc/google";

/** What to do when a Google Play request fails, by kind. */
export const playFailures: Record<GooglePlayErrorKind, string> = {
  network: "Check your internet connection, then try again.",
  refused: "Google Play refused the request. Try again later, or sign out and sign in again.",
  store: "bmac couldn't read the account token from the macOS Keychain. If a Keychain prompt appeared, allow it.",
  not_signed_in: "bmac has no usable account token for Google Play. Sign out, then sign in again.",
  not_checked_in: "Google Play isn't set up for this account yet. Try again.",
  terms_changed: "Google changed its terms. Try again to read the new ones.",
  unusable: "Google Play sent an answer bmac can't read. Try again in a moment.",
  unknown: "Something unexpected went wrong. Try again.",
};
