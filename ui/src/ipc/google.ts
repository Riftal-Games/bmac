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

/**
 * Whether Google Play asks for its terms. `content` is Google's text exactly as received, possibly markup, and is
 * what {@link googleAcceptTerms} must be given back. Google's marketing checkbox text is dropped here: bmac always
 * declines marketing e-mails, so nothing may offer that choice.
 */
export type GoogleTerms = { state: "not_required" } | { state: "required"; content: string };

/** Why a Google Play setup or terms command failed, or `unknown` for anything outside the backend's contract. */
export type GooglePlayErrorKind =
  | "network"
  | "refused"
  | "store"
  | "not_signed_in"
  | "not_checked_in"
  | "terms_changed"
  | "unusable"
  | "unknown";

const playKinds: readonly GooglePlayErrorKind[] = [
  "network",
  "refused",
  "store",
  "not_signed_in",
  "not_checked_in",
  "terms_changed",
  "unusable",
];

function toPlayKind(error: unknown): GooglePlayErrorKind {
  return playKinds.find((kind) => kind === error) ?? "unknown";
}

async function playCall(command: string, args?: Record<string, unknown>): Promise<unknown> {
  try {
    return await (args ? invoke<unknown>(command, args) : invoke<unknown>(command));
  } catch (error) {
    throw toPlayKind(error);
  }
}

/** Checks the device in and runs Google Play's setup; never accepts anything. Rejects with a {@link GooglePlayErrorKind}. */
export async function googleSetup(): Promise<GoogleTerms> {
  const { state, content } = ((await playCall("google_setup")) ?? {}) as { state?: unknown; content?: unknown };
  if (state === "not_required") return { state: "not_required" };
  if (state === "required" && typeof content === "string") return { state: "required", content };
  throw "unknown" satisfies GooglePlayErrorKind;
}

/**
 * Accepts Google Play's terms. Only the terms screen's Accept button may call this: that click is the user's
 * consent (ADR-002). `shown` is the raw `content` from {@link googleSetup} that the screen displayed. Rejects with
 * `terms_changed`, having accepted nothing, when Google now asks for other terms.
 */
export async function googleAcceptTerms(shown: string): Promise<"accepted" | "nothing_to_accept"> {
  const answer = await playCall("google_accept_terms", { shown });
  if (answer === "accepted" || answer === "nothing_to_accept") return answer;
  throw "unknown" satisfies GooglePlayErrorKind;
}
