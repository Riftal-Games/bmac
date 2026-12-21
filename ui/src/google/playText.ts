import type { GooglePlayErrorKind } from "../ipc/google";

/** What to do when a Google Play request fails, by kind. */
export const playFailures: Record<GooglePlayErrorKind, string> = {
  network: "Check your internet connection, then try again.",
  refused: "Google Play refused the request. Try again later, or sign out and sign in again.",
  store: "If a Keychain prompt appears, allow it, then try again.",
  not_signed_in: "Sign out, then sign in again.",
  not_checked_in: "Google Play isn't set up for this account yet. Try again.",
  terms_changed: "Google changed its terms. Try again to read the new ones.",
  unusable: "Google Play sent an answer that can't be used. Try again in a moment.",
  unknown: "Something unexpected went wrong. Try again.",
};
