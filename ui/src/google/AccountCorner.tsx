import { motion } from "motion/react";
import { AlertDialog, DropdownMenu } from "radix-ui";
import { useEffect, useRef, useState, type RefObject } from "react";
import type { GoogleErrorKind } from "../ipc/google";
import { ChevronIcon, SignOutIcon } from "../library/icons";
import { Spinner } from "./Spinner";
import { danger, ease, enter, focusRing, quiet } from "./styles";
import type { GoogleAccountState, useGoogleAccount } from "./useGoogleAccount";
import type { GoogleTermsState } from "./useGoogleTerms";

/** One line each, saying what to do. A cancelled sign-in needs none: the user closed the window on purpose. */
const signInFailures: Record<Exclude<GoogleErrorKind, "cancelled">, string> = {
  timed_out: "Sign-in timed out. Try again.",
  refused: "Google refused the sign-in. Try again or use another account.",
  network: "Couldn't reach Google. Check your connection.",
  store: "Couldn't save to the Keychain. Allow its prompt, then try again.",
  window: "Close the other Google window, then try again.",
  unknown: "Sign-in didn't finish. Try again.",
};

function signOutFailure(kind: GoogleErrorKind): string {
  return kind === "store"
    ? "Couldn't sign out. Allow the Keychain prompt, then try again."
    : "Couldn't sign out. Try again.";
}

const outline = `flex h-(--control-height) w-full items-center justify-center gap-2 rounded-md border border-border text-sm font-medium text-text transition-colors duration-(--duration-fast) ease-(--ease-out) hover:border-text-faint hover:bg-surface ${focusRing}`;

function FailureLine({ children }: { children: string }) {
  return (
    <motion.p {...enter} role="alert" className="flex items-start gap-2 px-1 text-xs leading-snug text-danger">
      <span aria-hidden className="mt-[5px] size-1.5 shrink-0 rounded-full bg-danger shadow-[var(--glow-danger)]" />
      {children}
    </motion.p>
  );
}

function Loading() {
  return (
    <div aria-hidden data-testid="account-loading" className="flex h-13 items-center gap-2.5 px-2">
      <span className="size-8 shrink-0 animate-pulse rounded-full bg-surface" />
      <span className="h-3 flex-1 animate-pulse rounded-full bg-surface" />
    </div>
  );
}

function CheckFailed({ onRetry, buttonRef }: { onRetry: () => void; buttonRef: RefObject<HTMLButtonElement | null> }) {
  return (
    <motion.div {...enter} role="alert" className="flex flex-col gap-2">
      <span className="flex items-center gap-2 px-1 text-xs text-danger">
        <span aria-hidden className="size-1.5 shrink-0 rounded-full bg-danger shadow-[var(--glow-danger)]" />
        Couldn't check the account
      </span>
      <motion.button ref={buttonRef} type="button" onClick={onRetry} whileTap={{ scale: 0.97 }} className={outline}>
        Retry
      </motion.button>
    </motion.div>
  );
}

function SignIn({
  state,
  onSignIn,
  buttonRef,
}: {
  state: Extract<GoogleAccountState, { status: "signed_out" | "signing_in" }>;
  onSignIn: () => void;
  buttonRef: RefObject<HTMLButtonElement | null>;
}) {
  const waiting = state.status === "signing_in";
  const failure = state.status === "signed_out" && state.failure !== "cancelled" ? state.failure : null;
  return (
    <div className="flex flex-col gap-2">
      {failure && <FailureLine>{signInFailures[failure]}</FailureLine>}
      {/* One button for both states, so focus stays put while Google's window is open. */}
      <motion.button
        ref={buttonRef}
        type="button"
        aria-disabled={waiting}
        onClick={waiting ? undefined : onSignIn}
        whileTap={waiting ? undefined : { scale: 0.97 }}
        className={`${outline} aria-disabled:cursor-progress aria-disabled:text-text-muted aria-disabled:hover:border-border aria-disabled:hover:bg-transparent`}
      >
        {waiting ? (
          <>
            <Spinner />
            Signing in
          </>
        ) : (
          "Sign in"
        )}
      </motion.button>
    </div>
  );
}

function ConfirmSignOut({
  open,
  onOpenChange,
  onConfirm,
  returnFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onConfirm: () => void;
  returnFocus: () => void;
}) {
  return (
    <AlertDialog.Root open={open} onOpenChange={onOpenChange}>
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
          aria-describedby={undefined}
          onCloseAutoFocus={(event) => {
            // Radix would focus the menu item that opened this dialog, which is gone with its closed menu.
            event.preventDefault();
            returnFocus();
          }}
        >
          <motion.div
            initial={{ opacity: 0, y: 8, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            transition={{ duration: 0.24, ease }}
            className="fixed top-1/2 left-1/2 z-50 flex w-[22rem] -translate-x-1/2 -translate-y-1/2 flex-col gap-5 rounded-lg border border-border bg-bg-raised p-6 shadow-[var(--shadow-raised)]"
          >
            <AlertDialog.Title className="font-display text-lg font-semibold tracking-tight">
              Sign out of Google?
            </AlertDialog.Title>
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
  avatarRef,
}: {
  state: Extract<GoogleAccountState, { status: "signed_in" | "signing_out" }>;
  onSignOut: () => void;
  avatarRef: RefObject<HTMLButtonElement | null>;
}) {
  const [confirming, setConfirming] = useState(false);
  const busy = state.status === "signing_out";
  const failure = state.status === "signed_in" ? state.failure : null;
  const name = state.email ?? "Google account";

  return (
    <div className="flex flex-col gap-2">
      {failure && <FailureLine>{signOutFailure(failure)}</FailureLine>}
      <DropdownMenu.Root>
        {/* A plain button: motion's tap gesture sends its own pointerdown on Enter, so the menu would toggle twice. */}
        <DropdownMenu.Trigger asChild>
          <button
            ref={avatarRef}
            type="button"
            aria-label="Account"
            className={`group flex h-13 w-full items-center gap-2.5 rounded-sm px-2 text-left transition-[background-color,scale] duration-(--duration-fast) ease-(--ease-out) hover:bg-surface/60 active:scale-[0.98] data-[state=open]:bg-surface ${focusRing}`}
          >
            <motion.span
              aria-hidden
              initial={{ scale: 0.6, opacity: 0 }}
              animate={{ scale: 1, opacity: 1 }}
              transition={{ duration: 0.32, ease }}
              className="grid size-8 shrink-0 place-items-center rounded-full bg-tile text-sm font-semibold text-text uppercase ring-accent/40 transition-shadow duration-(--duration-fast) ease-(--ease-out) group-hover:ring-2"
            >
              {state.email?.charAt(0) ?? "G"}
            </motion.span>
            <span className="min-w-0 flex-1 truncate text-[13px] text-text">{name}</span>
            <span className="flex text-text-muted">
              {busy ? <Spinner /> : <ChevronIcon />}
            </span>
          </button>
        </DropdownMenu.Trigger>
        <DropdownMenu.Portal>
          <DropdownMenu.Content
            asChild
            side="top"
            align="start"
            sideOffset={8}
            onCloseAutoFocus={(event) => {
              // The confirmation takes focus; the trigger would otherwise pull it back as the menu closes.
              if (confirming) event.preventDefault();
            }}
          >
            <motion.div
              initial={{ opacity: 0, y: 6, scale: 0.98 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              transition={{ duration: 0.18, ease }}
              className="z-30 flex w-(--radix-dropdown-menu-trigger-width) origin-(--radix-dropdown-menu-content-transform-origin) flex-col gap-1 rounded-md border border-border bg-surface p-2 shadow-[var(--shadow-popover)]"
            >
              <DropdownMenu.Label className="truncate px-3 pt-2.5 pb-2 text-[13px] text-text-muted select-text">
                {name}
              </DropdownMenu.Label>
              <DropdownMenu.Separator className="h-px bg-border" />
              <DropdownMenu.Item
                disabled={busy}
                onSelect={() => setConfirming(true)}
                className="flex h-(--control-height) cursor-default items-center gap-2.5 rounded-sm px-3 text-sm text-text outline-none transition-colors duration-(--duration-fast) ease-(--ease-out) data-disabled:text-text-muted data-highlighted:bg-surface-strong"
              >
                <SignOutIcon />
                Sign out
              </DropdownMenu.Item>
            </motion.div>
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>
      <ConfirmSignOut
        open={confirming}
        onOpenChange={setConfirming}
        onConfirm={onSignOut}
        returnFocus={() => avatarRef.current?.focus()}
      />
    </div>
  );
}

/** What the corner's live region says. Empty while an alert is on screen, since the alert is announced itself. */
function announcement(state: GoogleAccountState, terms: GoogleTermsState): string {
  switch (state.status) {
    case "loading":
    case "error":
    case "signed_out":
      return "";
    case "signing_in":
      return "Signing in";
    case "signing_out":
      return "Signing out";
    case "signed_in": {
      if (state.failure) return "";
      const who = state.email ? `Signed in as ${state.email}.` : "Signed in to Google.";
      return terms.status === "accepted" ? `${who} Google Play's terms accepted.` : who;
    }
  }
}

/**
 * The Google account in the sidebar's bottom corner (ADR-008): Sign in while signed out, an avatar menu with the
 * e-mail and Sign out while signed in. The frame owns the account, since downloads and Play's terms depend on it.
 */
export function AccountCorner({
  account,
  terms,
}: {
  account: ReturnType<typeof useGoogleAccount>;
  terms: GoogleTermsState;
}) {
  const { state, signIn, signOut, retry } = account;
  const corner = useRef<HTMLDivElement>(null);
  const signInButton = useRef<HTMLButtonElement>(null);
  const avatar = useRef<HTMLButtonElement>(null);
  const retryButton = useRef<HTMLButtonElement>(null);
  const previous = useRef(state.status);
  // Set by Retry, which the placeholder replaces while the account is checked again.
  const retried = useRef(false);

  useEffect(() => {
    // A finished check, sign-in or sign-out replaces the control that had focus, so focus follows to its
    // replacement. Focus elsewhere in the window stays where the user put it.
    const from = previous.current;
    previous.current = state.status;
    if (state.status === "loading") return;
    const afterRetry = retried.current && from === "loading";
    retried.current = false;
    const active = document.activeElement;
    if (active !== document.body && !corner.current?.contains(active)) return;
    if (afterRetry && state.status === "error") retryButton.current?.focus();
    if (afterRetry && state.status === "signed_out") signInButton.current?.focus();
    if (afterRetry && state.status === "signed_in") avatar.current?.focus();
    if (from === "signing_in" && state.status === "signed_in") avatar.current?.focus();
    if (from === "signing_out" && state.status === "signed_out") signInButton.current?.focus();
    if (from === "signing_out" && state.status === "signed_in") avatar.current?.focus();
  }, [state.status]);

  const checkAgain = () => {
    retried.current = true;
    retry();
  };

  let body;
  if (state.status === "loading") body = <Loading />;
  else if (state.status === "error") body = <CheckFailed onRetry={checkAgain} buttonRef={retryButton} />;
  else if (state.status === "signed_out" || state.status === "signing_in")
    body = <SignIn state={state} onSignIn={signIn} buttonRef={signInButton} />;
  else body = <SignedIn state={state} onSignOut={signOut} avatarRef={avatar} />;

  return (
    <div ref={corner} className="flex flex-col">
      {body}
      <p role="status" className="sr-only">
        {announcement(state, terms)}
      </p>
    </div>
  );
}
