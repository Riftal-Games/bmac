import { motion } from "motion/react";
import { AlertDialog } from "radix-ui";
import { useEffect, useId, useRef, type ReactNode, type Ref, type RefObject } from "react";
import type { GoogleErrorKind } from "../ipc/google";
import { Spinner } from "./Spinner";
import { danger, ease, enter, primary, quiet } from "./styles";
import { PlayStatus, PlayTermsDialog } from "./PlayTerms";
import type { GoogleAccountState, useGoogleAccount } from "./useGoogleAccount";
import type { GoogleTermsState, useGoogleTerms } from "./useGoogleTerms";

const signInFailures: Record<GoogleErrorKind, { title: string; body: string }> = {
  cancelled: { title: "Sign-in cancelled", body: "The Google window closed before sign-in finished. Nothing was stored." },
  timed_out: {
    title: "Sign-in timed out",
    body: "The Google window closes after 10 minutes without a finished sign-in. Try again when you're ready.",
  },
  refused: { title: "Google refused the sign-in", body: "Google didn't accept this sign-in. Try again, or use another account." },
  network: { title: "Couldn't reach Google", body: "Check your internet connection, then try again." },
  store: {
    title: "Couldn't use the Keychain",
    body: "bmac couldn't save the account token in the macOS Keychain. If a Keychain prompt appeared, allow it, then try again.",
  },
  window: {
    title: "Couldn't open the sign-in window",
    body: "If a Google sign-in window is already open, finish or close it first, then try again.",
  },
  unknown: { title: "Sign-in didn't finish", body: "Something unexpected went wrong. Try again." },
};

function keychainHint(kind: GoogleErrorKind, store: string): string {
  return kind === "store" ? store : "Something unexpected went wrong. Try again.";
}

/** A danger report is an alert; a neutral one is announced through the card's live region instead. */
function Report({ tone, title, children }: { tone: "neutral" | "danger"; title: string; children: string }) {
  const titleId = useId();
  const tones = { neutral: "border-border bg-surface/60", danger: "border-danger/40 bg-danger/10" };
  return (
    <motion.div
      {...enter}
      role={tone === "danger" ? "alert" : undefined}
      aria-labelledby={tone === "danger" ? titleId : undefined}
      className={`flex flex-col gap-0.5 rounded-md border px-4 py-3 text-sm ${tones[tone]}`}
    >
      <span id={titleId} className={`font-semibold ${tone === "danger" ? "text-danger" : "text-text"}`}>
        {title}
      </span>
      <span className="text-text-muted">{children}</span>
    </motion.div>
  );
}

function Notice() {
  const titleId = useId();
  const points = [
    "You sign in on Google's own page, in a separate window. bmac does not read your password.",
    "bmac is not certified by Google. To download the game, it presents itself to Google Play as an Android device.",
    "Your account token is kept in the macOS Keychain on this Mac.",
  ];
  return (
    <div role="note" aria-labelledby={titleId} className="rounded-md border border-warning/30 bg-warning/5 px-4 py-3">
      <h3 id={titleId} className="text-xs font-semibold tracking-wide text-warning uppercase">
        Before you sign in
      </h3>
      <ul className="mt-2 flex flex-col gap-1.5 text-sm text-text-muted">
        {points.map((point) => (
          <li key={point} className="flex gap-2.5">
            <span aria-hidden className="mt-[7px] size-1.5 shrink-0 rounded-full bg-warning/70" />
            <span>{point}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

function SignedOut({
  state,
  onSignIn,
  buttonRef,
}: {
  state: Extract<GoogleAccountState, { status: "signed_out" | "signing_in" }>;
  onSignIn: () => void;
  buttonRef: Ref<HTMLButtonElement>;
}) {
  const waiting = state.status === "signing_in";
  const failure = state.status === "signed_out" ? state.failure : null;
  return (
    <motion.div key="signed-out" {...enter} className="flex flex-col gap-4">
      <Notice />
      {failure && (
        <Report tone={failure === "cancelled" ? "neutral" : "danger"} title={signInFailures[failure].title}>
          {signInFailures[failure].body}
        </Report>
      )}
      <div className="flex flex-wrap items-center gap-4">
        <motion.button
          ref={buttonRef}
          type="button"
          aria-disabled={waiting}
          onClick={waiting ? undefined : onSignIn}
          whileHover={waiting ? undefined : { y: -1 }}
          whileTap={waiting ? undefined : { scale: 0.96 }}
          className={`flex items-center gap-2 aria-disabled:cursor-progress aria-disabled:opacity-70 ${primary}`}
        >
          {waiting && <Spinner />}
          Sign in with Google
        </motion.button>
        {waiting && (
          <motion.div {...enter} className="flex flex-col text-sm">
            <span className="font-medium text-text">Waiting for Google</span>
            <span className="text-text-muted">
              Finish signing in in the Google window. It closes by itself when you're done.
            </span>
          </motion.div>
        )}
      </div>
    </motion.div>
  );
}

function SignOutButton({
  busy,
  onConfirm,
  trigger,
}: {
  busy: boolean;
  onConfirm: () => void;
  trigger: RefObject<HTMLButtonElement | null>;
}) {
  return (
    <AlertDialog.Root>
      <AlertDialog.Trigger asChild>
        <motion.button
          ref={trigger}
          type="button"
          aria-disabled={busy}
          onClick={(event) => busy && event.preventDefault()}
          whileTap={busy ? undefined : { scale: 0.96 }}
          className={`flex items-center gap-2 aria-disabled:cursor-progress aria-disabled:opacity-70 ${quiet}`}
        >
          {busy && <Spinner />}
          Sign out
        </motion.button>
      </AlertDialog.Trigger>
      <AlertDialog.Portal>
        <AlertDialog.Overlay asChild>
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            transition={{ duration: 0.2 }}
            className="fixed inset-0 z-40 bg-bg/70 backdrop-blur-sm"
          />
        </AlertDialog.Overlay>
        <AlertDialog.Content
          asChild
          onCloseAutoFocus={(event) => {
            // Radix falls back to the body when the trigger is gone, which happens after a quick sign-out; the
            // card then moves focus to the sign-in button itself.
            event.preventDefault();
            trigger.current?.focus();
          }}
        >
          <motion.div
            initial={{ opacity: 0, y: 8, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            transition={{ duration: 0.24, ease }}
            className="fixed top-1/2 left-1/2 z-50 flex w-[24rem] -translate-x-1/2 -translate-y-1/2 flex-col gap-4 rounded-lg border border-border bg-bg-raised p-6 shadow-[var(--shadow-raised)]"
          >
            <div className="flex flex-col gap-1.5">
              <AlertDialog.Title className="font-display text-lg font-semibold tracking-tight">
                Sign out of Google?
              </AlertDialog.Title>
              <AlertDialog.Description className="text-sm text-text-muted">
                bmac removes the account token from the macOS Keychain. You need to sign in again to download game
                versions.
              </AlertDialog.Description>
            </div>
            <div className="flex justify-end gap-2">
              <AlertDialog.Cancel className={quiet}>Cancel</AlertDialog.Cancel>
              <AlertDialog.Action onClick={onConfirm} className={danger}>
                Sign out
              </AlertDialog.Action>
            </div>
          </motion.div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

function SignedIn({
  state,
  onSignOut,
  summaryRef,
  signOutRef,
  children,
}: {
  state: Extract<GoogleAccountState, { status: "signed_in" | "signing_out" }>;
  onSignOut: () => void;
  summaryRef: Ref<HTMLDivElement>;
  signOutRef: RefObject<HTMLButtonElement | null>;
  children: ReactNode;
}) {
  const failure = state.status === "signed_in" ? state.failure : null;
  return (
    <motion.div key="signed-in" {...enter} className="flex flex-col gap-4">
      <div className="flex items-center gap-4">
        <motion.span
          aria-hidden
          initial={{ scale: 0.6, opacity: 0 }}
          animate={{ scale: 1, opacity: 1 }}
          transition={{ duration: 0.32, ease }}
          className="grid size-11 shrink-0 place-items-center rounded-full bg-accent font-display text-lg font-bold text-accent-ink uppercase shadow-[var(--glow-accent)]"
        >
          {state.email?.charAt(0) ?? "G"}
        </motion.span>
        <div ref={summaryRef} tabIndex={-1} className="flex min-w-0 flex-1 flex-col outline-none">
          {state.email ? (
            <>
              <span className="text-xs text-text-faint">Signed in as</span>
              <span className="truncate font-mono text-sm font-semibold text-text select-text">{state.email}</span>
            </>
          ) : (
            <span className="text-sm font-semibold text-text">Signed in to Google</span>
          )}
        </div>
        <SignOutButton busy={state.status === "signing_out"} onConfirm={onSignOut} trigger={signOutRef} />
      </div>
      {failure && (
        <Report tone="danger" title="Couldn't sign out">
          {keychainHint(failure, "bmac couldn't remove the account token from the macOS Keychain. Try again.")}
        </Report>
      )}
      {children}
    </motion.div>
  );
}

function Loading() {
  return (
    <motion.div key="loading" {...enter} aria-hidden className="flex items-center gap-4">
      <span className="size-11 animate-pulse rounded-full bg-surface" />
      <span className="flex flex-1 flex-col gap-2">
        <span className="h-2.5 w-20 animate-pulse rounded-full bg-surface/70" />
        <span className="h-3.5 w-48 animate-pulse rounded-full bg-surface" />
      </span>
    </motion.div>
  );
}

function CheckFailed({ kind, onRetry }: { kind: GoogleErrorKind; onRetry: () => void }) {
  const titleId = useId();
  return (
    <motion.div key="error" {...enter} role="alert" aria-labelledby={titleId} className="flex items-center gap-4">
      <span
        aria-hidden
        className="grid size-11 shrink-0 place-items-center rounded-full border border-danger/40 bg-danger/10 font-display text-lg font-bold text-danger"
      >
        !
      </span>
      <div className="flex min-w-0 flex-1 flex-col">
        <span id={titleId} className="text-sm font-semibold text-text">
          Couldn't check the Google account
        </span>
        <span className="text-sm text-text-muted">
          {keychainHint(kind, "bmac couldn't read the macOS Keychain. If a Keychain prompt appeared, allow it.")}
        </span>
      </div>
      <motion.button type="button" onClick={onRetry} whileTap={{ scale: 0.96 }} className={danger}>
        Retry
      </motion.button>
    </motion.div>
  );
}

const badges: Record<GoogleAccountState["status"], { label: string; tone: string } | null> = {
  loading: null,
  error: null,
  signed_out: { label: "Signed out", tone: "border-border bg-surface text-text-faint" },
  signing_in: { label: "Signing in", tone: "border-warning/40 bg-warning/10 text-warning" },
  signed_in: { label: "Signed in", tone: "border-accent/40 bg-accent/10 text-accent" },
  signing_out: { label: "Signing out", tone: "border-warning/40 bg-warning/10 text-warning" },
};

function playAnnouncement(terms: GoogleTermsState): string {
  switch (terms.status) {
    case "idle":
      return "";
    case "checking":
      return terms.changed ? "Google changed its terms. Fetching the new text." : "Checking Google Play.";
    case "check_failed":
      return "";
    case "required":
      return "Google Play's terms need your answer. Downloads stay off until you accept them.";
    case "not_required":
      return "Google Play is ready.";
    case "accepted":
      return "You accepted Google Play's terms. Google Play is ready.";
  }
}

/** What the card's live region says. Empty while an alert is on screen, since the alert is announced itself. */
function announcement(state: GoogleAccountState, terms: GoogleTermsState): string {
  switch (state.status) {
    case "loading":
      return "Checking your Google account";
    case "error":
      return "";
    case "signed_out":
      if (state.failure === "cancelled") return `${signInFailures.cancelled.title}. ${signInFailures.cancelled.body}`;
      return state.failure ? "" : "Not signed in to Google";
    case "signing_in":
      return "Waiting for Google to finish the sign-in";
    case "signed_in": {
      if (state.failure || terms.status === "check_failed") return "";
      const who = state.email ? `Signed in as ${state.email}.` : "Signed in to Google. No e-mail is stored for this account.";
      return `${who} ${playAnnouncement(terms)}`.trim();
    }
    case "signing_out":
      return "Signing out of Google";
  }
}

/**
 * The Google account card on the developer-only "Get the game" screen, with Google Play's setup and terms for the
 * signed-in account. bmac shows no credential field. The screen owns both hooks, since downloads depend on them.
 */
export function GoogleAccount({
  account,
  terms,
}: {
  account: ReturnType<typeof useGoogleAccount>;
  terms: ReturnType<typeof useGoogleTerms>;
}) {
  const { state, signIn, signOut, retry } = account;
  const titleId = useId();
  const signInButton = useRef<HTMLButtonElement>(null);
  const summary = useRef<HTMLDivElement>(null);
  const signOutButton = useRef<HTMLButtonElement>(null);
  const reviewButton = useRef<HTMLButtonElement>(null);
  const playRow = useRef<HTMLDivElement>(null);
  const previous = useRef(state.status);

  useEffect(() => {
    // The focused control is replaced on a finished sign-in or sign-out, so focus follows to what replaced it. A
    // failed sign-out puts it back on the trigger, which the closing dialog may have left unfocused.
    const from = previous.current;
    if (from === "signing_in" && state.status === "signed_in") summary.current?.focus();
    if (from === "signing_out" && state.status === "signed_out") signInButton.current?.focus();
    if (from === "signing_out" && state.status === "signed_in") signOutButton.current?.focus();
    previous.current = state.status;
  }, [state.status]);

  let body: ReactNode;
  if (state.status === "loading") body = <Loading />;
  else if (state.status === "error") body = <CheckFailed kind={state.kind} onRetry={retry} />;
  else if (state.status === "signed_out" || state.status === "signing_in")
    body = <SignedOut state={state} onSignIn={signIn} buttonRef={signInButton} />;
  else
    body = (
      <SignedIn state={state} onSignOut={signOut} summaryRef={summary} signOutRef={signOutButton}>
        <PlayStatus terms={terms} reviewRef={reviewButton} rowRef={playRow} />
      </SignedIn>
    );

  // The terms screen hands focus back to whatever now stands for the terms: Review after Not now, or the Play row.
  const afterTerms = () => (reviewButton.current ?? playRow.current)?.focus();

  const badge = badges[state.status];
  return (
    <section
      aria-labelledby={titleId}
      className="overflow-hidden rounded-lg border border-border bg-bg-raised shadow-[var(--shadow-raised)]"
    >
      <div className="flex items-center justify-between border-b border-border bg-surface/40 px-5 py-2.5 text-xs">
        <h2 id={titleId} className="font-medium text-text-muted">
          Google account
        </h2>
        {badge && (
          <motion.span
            key={badge.label}
            initial={{ opacity: 0, scale: 0.9 }}
            animate={{ opacity: 1, scale: 1 }}
            transition={{ duration: 0.2, ease }}
            className={`rounded-full border px-2 py-0.5 text-[11px] font-medium ${badge.tone}`}
          >
            {badge.label}
          </motion.span>
        )}
      </div>
      <div className="px-5 py-4">{body}</div>
      <p role="status" className="sr-only">
        {announcement(state, terms.state)}
      </p>
      <PlayTermsDialog terms={terms} onClosed={afterTerms} />
    </section>
  );
}
