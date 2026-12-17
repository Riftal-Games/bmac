import { useCallback, useEffect, useRef, useState } from "react";
import { googleAcceptTerms, googleSetup, type GooglePlayErrorKind, type GoogleTerms } from "../ipc/google";
import { termsParagraphs } from "./termsText";

export type GoogleTermsState =
  | { status: "idle" }
  | { status: "checking"; changed: boolean }
  | { status: "check_failed"; kind: GooglePlayErrorKind }
  | { status: "not_required" }
  | {
      status: "required";
      /** Google's raw text: what the screen shows and what Accept sends back. */
      content: string;
      /** The text shown. Empty when nothing visible remains, and then the terms cannot be accepted. */
      paragraphs: string[][];
      accepting: boolean;
      changed: boolean;
      failure: GooglePlayErrorKind | null;
    }
  | { status: "accepted" };

type Check = { signedIn: boolean; attempt: number; changed: boolean };

function settled(terms: GoogleTerms, changed: boolean): GoogleTermsState {
  return terms.state === "required"
    ? {
        status: "required",
        content: terms.content,
        paragraphs: termsParagraphs(terms.content),
        accepting: false,
        changed,
        failure: null,
      }
    : { status: "not_required" };
}

/**
 * Google Play's setup for the signed-in account, and its terms. Nothing here accepts terms on its own: setup,
 * retries and a new sign-in only read them, and {@link accept} is for the terms screen's Accept button alone.
 */
export function useGoogleTerms(signedIn: boolean): {
  state: GoogleTermsState;
  /** Whether the terms screen is showing. It opens by itself when Google asks for terms. */
  open: boolean;
  /** Google asks for terms the user has not accepted, so downloads stay off. */
  termsRequired: boolean;
  /** Play's setup is done and no terms are outstanding: downloads may start. */
  ready: boolean;
  accept: () => void;
  dismiss: () => void;
  review: () => void;
  retry: () => void;
} {
  const [check, setCheck] = useState<Check>({ signedIn, attempt: 0, changed: false });
  const [state, setState] = useState<GoogleTermsState>(signedIn ? { status: "checking", changed: false } : { status: "idle" });
  const [open, setOpen] = useState(true);
  // Bumped whenever an answer may no longer apply: a new check, a sign-out, or unmount.
  const epoch = useRef(0);
  const busy = useRef(false);

  // A change of account restarts from scratch during render, so a previous account's answer is never shown.
  if (check.signedIn !== signedIn) {
    setCheck({ signedIn, attempt: check.attempt + 1, changed: false });
    setState(signedIn ? { status: "checking", changed: false } : { status: "idle" });
    setOpen(true);
  }

  useEffect(() => {
    const mine = ++epoch.current;
    busy.current = false;
    if (!check.signedIn) return;
    googleSetup().then(
      (terms) => {
        if (epoch.current === mine) setState(settled(terms, check.changed));
      },
      (kind: GooglePlayErrorKind) => {
        if (epoch.current === mine) setState({ status: "check_failed", kind });
      },
    );
    return () => {
      epoch.current += 1;
    };
  }, [check]);

  const retry = useCallback(() => {
    setState({ status: "checking", changed: false });
    setOpen(true);
    setCheck((current) => ({ ...current, attempt: current.attempt + 1, changed: false }));
  }, []);

  // Terms the screen cannot show cannot be accepted: the user would agree to text they never saw.
  const content =
    state.status === "required" && !state.accepting && state.paragraphs.length > 0 ? state.content : null;
  const accept = useCallback(() => {
    // A ref, not state, stops a second call: two clicks can land before React re-renders.
    if (content === null || busy.current) return;
    busy.current = true;
    const mine = epoch.current;
    setState((current) => (current.status === "required" ? { ...current, accepting: true, failure: null } : current));
    googleAcceptTerms(content).then(
      (answer) => {
        if (epoch.current !== mine) return;
        busy.current = false;
        setState(answer === "accepted" ? { status: "accepted" } : { status: "not_required" });
      },
      (kind: GooglePlayErrorKind) => {
        if (epoch.current !== mine) return;
        busy.current = false;
        if (kind === "terms_changed") {
          // The new terms are only fetched and shown; accepting them takes another click.
          setState({ status: "checking", changed: true });
          setCheck((current) => ({ ...current, attempt: current.attempt + 1, changed: true }));
          return;
        }
        setState((current) => (current.status === "required" ? { ...current, accepting: false, failure: kind } : current));
      },
    );
  }, [content]);

  const dismiss = useCallback(() => setOpen(false), []);
  const review = useCallback(() => setOpen(true), []);

  return {
    state,
    open: open && (state.status === "required" || (state.status === "checking" && state.changed)),
    termsRequired: state.status === "required" || (state.status === "checking" && state.changed),
    ready: state.status === "not_required" || state.status === "accepted",
    accept,
    dismiss,
    review,
    retry,
  };
}
