import { invoke } from "@tauri-apps/api/core";

/** The Google account as the UI may know it. There is deliberately no token field. */
export type GoogleAccount = { state: "signed_in"; email: string | null } | { state: "signed_out" };

/**
 * Why a Google command failed: the backend's `ErrorKind`, or `unknown` for anything outside that contract. The
 * backend's own text is never passed on.
 */
export type GoogleErrorKind = "cancelled" | "timed_out" | "refused" | "network" | "store" | "window" | "unknown";

const kinds: readonly GoogleErrorKind[] = ["cancelled", "timed_out", "refused", "network", "store", "window"];

function toKind(error: unknown): GoogleErrorKind {
  return kinds.find((kind) => kind === error) ?? "unknown";
}

// Builds a fresh object from the two known fields, so nothing else the backend sends reaches a component.
function toAccount(wire: unknown): GoogleAccount {
  const { state, email } = (wire ?? {}) as { state?: unknown; email?: unknown };
  if (state === "signed_out") return { state: "signed_out" };
  if (state === "signed_in") return { state: "signed_in", email: typeof email === "string" ? email : null };
  throw "unknown" satisfies GoogleErrorKind;
}

async function call(command: "google_status" | "google_sign_in" | "google_sign_out"): Promise<GoogleAccount> {
  let wire: unknown;
  try {
    wire = await invoke<unknown>(command);
  } catch (error) {
    throw toKind(error);
  }
  return toAccount(wire);
}

/** Whether an account token is stored. Rejects with a {@link GoogleErrorKind}. */
export function googleStatus(): Promise<GoogleAccount> {
  return call("google_status");
}

/**
 * Opens Google's sign-in page in its own bmac window and resolves once the window has closed. Rejects with a
 * {@link GoogleErrorKind}; `window` also means a sign-in window is already open.
 */
export function googleSignIn(): Promise<GoogleAccount> {
  return call("google_sign_in");
}

/** Removes the stored account from the macOS Keychain. Rejects with a {@link GoogleErrorKind}. */
export function googleSignOut(): Promise<GoogleAccount> {
  return call("google_sign_out");
}
