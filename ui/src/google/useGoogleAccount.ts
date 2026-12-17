import { useCallback, useEffect, useRef, useState } from "react";
import { googleSignIn, googleSignOut, googleStatus, type GoogleAccount, type GoogleErrorKind } from "../ipc/google";

export type GoogleAccountState =
  | { status: "loading" }
  | { status: "error"; kind: GoogleErrorKind }
  | { status: "signed_out"; failure: GoogleErrorKind | null }
  | { status: "signing_in" }
  | { status: "signed_in"; email: string | null; failure: GoogleErrorKind | null }
  | { status: "signing_out"; email: string | null };

/** Whether an account is stored. Signing out still counts until it finishes, since a failed sign-out keeps it. */
export function hasAccount(state: GoogleAccountState): boolean {
  return state.status === "signed_in" || state.status === "signing_out";
}

function settled(account: GoogleAccount): GoogleAccountState {
  return account.state === "signed_in"
    ? { status: "signed_in", email: account.email, failure: null }
    : { status: "signed_out", failure: null };
}

/** The stored Google account, with sign-in and sign-out. */
export function useGoogleAccount(): {
  state: GoogleAccountState;
  signIn: () => void;
  signOut: () => void;
  retry: () => void;
} {
  const [state, setState] = useState<GoogleAccountState>({ status: "loading" });
  const [attempt, setAttempt] = useState(0);
  const busy = useRef(false);

  useEffect(() => {
    // A check that a newer one replaced (a retry, or Strict Mode's second run) must not overwrite its answer.
    let cancelled = false;
    googleStatus().then(
      (account) => {
        if (!cancelled) setState(settled(account));
      },
      (kind: GoogleErrorKind) => {
        if (!cancelled) setState({ status: "error", kind });
      },
    );
    return () => {
      cancelled = true;
    };
  }, [attempt]);

  const retry = useCallback(() => {
    setState({ status: "loading" });
    setAttempt((current) => current + 1);
  }, []);

  // A ref, not state, guards against a second call: two clicks can land before React re-renders.
  const signIn = useCallback(() => {
    if (busy.current) return;
    busy.current = true;
    setState({ status: "signing_in" });
    googleSignIn()
      .then(settled, (kind: GoogleErrorKind): GoogleAccountState => ({ status: "signed_out", failure: kind }))
      .then((next) => {
        busy.current = false;
        setState(next);
      });
  }, []);

  const email = state.status === "signed_in" ? state.email : null;
  const signOut = useCallback(() => {
    if (busy.current) return;
    busy.current = true;
    setState({ status: "signing_out", email });
    googleSignOut()
      .then(settled, (kind: GoogleErrorKind): GoogleAccountState => ({ status: "signed_in", email, failure: kind }))
      .then((next) => {
        busy.current = false;
        setState(next);
      });
  }, [email]);

  return { state, signIn, signOut, retry };
}
